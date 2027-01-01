use super::{
    GrayConfig, Label, Write, c_int, choose, dose_settings, gray_adaptive_settings,
    gray_profile_current, gray_settings_ui_transition_test, immediate_save, retarget,
    screen_failed, settings_save, strength_save,
};

fn select_setting(
    config: GrayConfig,
    strength_value: u8,
    immediate: bool,
    selected: &mut u32,
) -> (c_int, c_int) {
    let strengths = ["STOCK -15V", "WEAKER -13V", "WEAKER -11V", "WEAKER -9V"];
    let mut gain = Label::new();
    let mut scans = Label::new();
    let mut strength = Label::new();
    let mut pair = Label::new();
    let _ = write!(gain, "RETARGET DOSE: {}%", retarget(config));
    let _ = write!(
        scans,
        "SCANS/FRAME: {}",
        if immediate {
            "PAIR"
        } else if config.scan_policy != 0 {
            "1"
        } else {
            "AUTO 1-2"
        }
    );
    let _ = write!(strength, "LIGHTEN: {}", strengths[strength_value as usize]);
    let _ = write!(
        pair,
        "PAIR HOLD MODE: {}",
        if immediate { "ON" } else { "OFF" }
    );
    let items = [
        c"LIGHTEN DOSES".as_ptr(),
        c"DARKEN DOSES".as_ptr(),
        gain.ptr(),
        scans.ptr(),
        c"RUN TRANSITION TEST".as_ptr(),
        strength.ptr(),
        pair.ptr(),
        c"HISTORY / SELECTIVE".as_ptr(),
        c"\x1bBACK".as_ptr(),
    ];
    let mut direction = 1;
    let choice = choose(
        c"GRAYSCALE TUNING",
        c"LIVE / SAVED / NO CLEAN",
        &items,
        selected,
        &mut direction,
    );
    (choice, direction)
}

fn edit_tuning(config: GrayConfig, immediate: bool, choice: c_int, direction: c_int) {
    let mut next = config;
    if choice == 2 {
        if direction > 0 && next.retarget_gain < 4 {
            next.retarget_gain += 1;
        }
        if direction < 0 && next.retarget_gain > 0 {
            next.retarget_gain -= 1;
        }
    } else {
        if immediate {
            return;
        }
        next.scan_policy ^= 1;
    }
    if next != config {
        settings_save(next);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn gray_settings_ui_open() {
    let mut selected = 0;
    while !screen_failed() {
        let config = gray_profile_current().tuning;
        let strength_value = gray_profile_current().strength;
        let immediate = gray_profile_current().immediate != 0;
        let (choice, direction) = select_setting(config, strength_value, immediate, &mut selected);
        match choice {
            c if c < 0 || c == 8 => return,
            7 => gray_adaptive_settings(),
            6 => {
                immediate_save(!immediate);
            }
            5 => {
                let value = if direction > 0 {
                    strength_value.saturating_add(1).min(3)
                } else {
                    strength_value.saturating_sub(1)
                };
                if value != strength_value {
                    strength_save(u32::from(value));
                }
            }
            // SAFETY: The menu task owns the display until the selected test finishes.
            4 => unsafe { gray_settings_ui_transition_test() },
            0 | 1 => dose_settings(choice == 0),
            _ => edit_tuning(config, immediate, choice, direction),
        }
    }
}
