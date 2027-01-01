use super::{
    CStr, Label, Write, change_global, choose, display_config, dither_settings,
    gray_settings_ui_open, gray_settings_ui_transition_test, preset_ui_open, ptr,
    recovery_settings, rows, screen_failed, text,
};
#[cfg(feature = "gdem")]
use super::{c_char, gdem_darkness, gdem_darkness_name, gdem_darkness_save, notice};

fn advanced() {
    let mut selected = 0;
    while !screen_failed() {
        let config = display_config::display_config_get();
        let gray = config.mode == 1;
        let mut active = [0; 23];
        // SAFETY: the preset writer reserves a NUL inside the supplied length.
        // Borrow the result only while the stack buffer lives.
        let active_label = unsafe {
            crate::display_preset::display_preset_active_label(
                config.mode,
                active.as_mut_ptr(),
                active.len(),
            );
            CStr::from_ptr(active.as_ptr())
        };
        let mut preset = Label::new();
        let _ = write!(preset, "PANEL PRESET: {}", text(active_label));
        let items = [
            preset.ptr(),
            c"PANEL TUNING".as_ptr(),
            c"TRANSITION TEST".as_ptr(),
            c"RECOVERY TUNING".as_ptr(),
        ];
        let count = if !gray {
            2
        } else if unsafe { display_config::display_config_recovery(&config) }.is_null() {
            3
        } else {
            4
        };
        // SAFETY: the preset label stays in scope alongside the static tuning names.
        match unsafe {
            choose(
                c"ADVANCED DISPLAY",
                &items[..count],
                &mut selected,
                ptr::null_mut(),
            )
        } {
            c if c < 0 => return,
            0 => preset_ui_open(),
            1 if gray => unsafe { gray_settings_ui_open() },
            1 => dither_settings(),
            2 => unsafe { gray_settings_ui_transition_test() },
            _ => recovery_settings(),
        }
    }
}
#[cfg(feature = "gdem")]
fn darkness() {
    let items: [*const c_char; 5] =
        core::array::from_fn(|i| unsafe { gdem_darkness_name(i as u32) });
    let mut selected = unsafe { gdem_darkness() };
    // SAFETY: each darkness name is a static string from the platform level table.
    let choice = unsafe { choose(c"DARKNESS", &items, &mut selected, ptr::null_mut()) };
    if choice >= 0 && !unsafe { gdem_darkness_save(choice as u32) } {
        notice(c"COULD NOT SAVE SETTING", c"PREVIOUS VALUE KEPT");
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn video_ui_open() {
    let mut selected = 0;
    while !screen_failed() {
        let config = display_config::display_config_get();
        let (rows, count) = rows(&config);
        let mut labels: [Label; 5] = core::array::from_fn(|_| Label::new());
        let mut items = [ptr::null(); 6];
        for i in 0..count {
            let _ = write!(
                labels[i],
                "{}: {}",
                text(rows[i].name),
                text(rows[i].label(rows[i].value(&config)))
            );
            items[i] = labels[i].ptr();
        }
        let mut shown = count;
        if config.mode != 2 {
            #[cfg(feature = "gdem")]
            {
                // SAFETY: the platform maps every level to a static, terminated label.
                let level = unsafe { CStr::from_ptr(gdem_darkness_name(gdem_darkness())) };
                let _ = write!(labels[4], "DARKNESS: {}", text(level));
                items[shown] = labels[4].ptr();
                shown += 1;
            }
            items[shown] = c"ADVANCED".as_ptr();
            shown += 1;
        }
        // SAFETY: the populated prefix points to live formatted labels or the static advanced action.
        let choice = unsafe { choose(c"DISPLAY", &items[..shown], &mut selected, ptr::null_mut()) };
        if choice < 0 {
            return;
        }
        if (choice as usize) < count {
            change_global(rows[choice as usize]);
        } else if choice as usize + 1 == shown {
            advanced();
        } else {
            #[cfg(feature = "gdem")]
            darkness();
        }
    }
}
