#[cfg(target_arch = "xtensa")]
use super::esp_log_write;
#[cfg(not(target_arch = "xtensa"))]
use super::host_log;
use super::{
    Label, Setting, Write, active_preset, c_char, choose, display_config, notice,
    preset_ui_activate, ptr, screen_failed, settings_ui_save,
};

pub(super) fn save_global(setting: Setting, value: u32) -> bool {
    let mut next = display_config::display_config_get();
    let previous = setting.value(&next);
    if value == previous {
        return true;
    }
    // SAFETY: the setting key is a static C literal and both preference values pass by value.
    if unsafe { settings_ui_save(setting.key.as_ptr(), value as u8, previous as u8) } != 0 {
        notice(c"COULD NOT SAVE SETTING", c"PREVIOUS VALUE KEPT");
        return false;
    }
    setting.assign(&mut next, value);
    // SAFETY: the display owner updates a local snapshot, which the setter copies synchronously.
    unsafe {
        display_config::display_config_set(&next);
    }
    #[cfg(target_arch = "xtensa")]
    // SAFETY: the SDK log consumes the live C key and one unsigned setting value.
    unsafe {
        esp_log_write(
            3,
            c"player".as_ptr(),
            c"PLAYER_SETTINGS,%s,%u\n".as_ptr(),
            setting.key.as_ptr(),
            value,
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: the fixture log consumes the live C key and one unsigned setting value.
    unsafe {
        host_log(
            b'I' as c_char,
            c"player".as_ptr(),
            c"PLAYER_SETTINGS,%s,%u".as_ptr(),
            setting.key.as_ptr(),
            value,
        );
    }
    true
}
pub(super) fn change_global(setting: Setting) {
    let config = display_config::display_config_get();
    let mut selected = setting.value(&config);
    if setting.count == 2 {
        save_global(setting, u32::from(selected == 0));
        return;
    }
    let count = setting.choices(&config);
    let items: [*const c_char; 4] = core::array::from_fn(|i| setting.label(i as u32).as_ptr());
    // SAFETY: the profile label functions return static C strings for every choice.
    let choice = unsafe {
        choose(
            setting.title,
            &items[..count],
            &mut selected,
            ptr::null_mut(),
        )
    };
    if choice >= 0 {
        save_global(setting, choice as u32);
    }
}
pub(super) fn dither_settings() {
    let mut selected = 0;
    while !screen_failed() {
        let config = display_config::display_config_get();
        let mut black = Label::new();
        let mut white = Label::new();
        let _ = write!(black, "BLACK PULSES: {}", config.dither_black_pulses);
        let _ = write!(white, "WHITE PULSES: {}", config.dither_white_pulses);
        let mut direction = 1;
        // SAFETY: black and white own terminated buffers and direction is a separate local.
        let choice = unsafe {
            choose(
                c"DITHERED TUNING",
                &[black.ptr(), white.ptr()],
                &mut selected,
                &mut direction,
            )
        };
        if choice < 0 {
            return;
        }
        let Some(mut next) = active_preset(0) else {
            return;
        };
        let value = if choice == 0 {
            &mut next.black_pulses
        } else {
            &mut next.white_pulses
        };
        *value = 1 + ((*value - 1 + if direction > 0 { 1 } else { 7 }) % 8);
        // SAFETY: next is an owned preset snapshot and activation copies the adjusted pulses.
        if unsafe { preset_ui_activate(&next, true) } != 0 {
            notice(c"COULD NOT SAVE PULSES", c"PREVIOUS VALUE KEPT");
        } else {
            #[cfg(target_arch = "xtensa")]
            // SAFETY: the SDK log consumes two pulse counts promoted to unsigned ints.
            unsafe {
                esp_log_write(
                    3,
                    c"player".as_ptr(),
                    c"PLAYER_DITHER_SETTINGS,black,%u,white,%u\n".as_ptr(),
                    u32::from(next.black_pulses),
                    u32::from(next.white_pulses),
                );
            }
            #[cfg(not(target_arch = "xtensa"))]
            // SAFETY: the fixture log consumes two pulse counts promoted to unsigned ints.
            unsafe {
                host_log(
                    b'I' as c_char,
                    c"player".as_ptr(),
                    c"PLAYER_DITHER_SETTINGS,black,%u,white,%u".as_ptr(),
                    u32::from(next.black_pulses),
                    u32::from(next.white_pulses),
                );
            }
        }
    }
}
