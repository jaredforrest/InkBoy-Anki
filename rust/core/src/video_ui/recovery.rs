use super::{
    CStr, GRAPHICS, Label, Recovery, Write, choose, display_config, menu_confirm, notice, ptr,
    save_global, screen_failed, settings_ui_save_recovery, text,
};

struct Tuning {
    name: &'static CStr,
    values: &'static [u8],
    labels: &'static [&'static CStr],
}
const TUNING: [Tuning; 6] = [
    Tuning {
        name: c"BLACK PULSES",
        values: if cfg!(feature = "gdem") {
            &[1, 2, 4, 6]
        } else {
            &[1, 2, 4]
        },
        labels: if cfg!(feature = "gdem") {
            &[c"1", c"2", c"4", c"6"]
        } else {
            &[c"1", c"2", c"4"]
        },
    },
    Tuning {
        name: c"LIGHT RETURN",
        values: &[4, 5, 6, 7, 8],
        labels: &[c"2", c"2.5", c"3", c"3.5", c"4"],
    },
    Tuning {
        name: c"DARK RETURN",
        values: &[2, 3, 4],
        labels: &[c"1", c"1.5", c"2"],
    },
    Tuning {
        name: c"GROUPS",
        values: &[2, 4, 8, 16],
        labels: &[c"2", c"4", c"8", c"16"],
    },
    Tuning {
        name: c"TILE SIZE",
        values: &[8, 16],
        labels: &[c"8", c"16"],
    },
    Tuning {
        name: c"PATH MEMORY",
        values: &[0, 1],
        labels: &[c"1 SEC", c"UNTIL STILL"],
    },
];
fn tuning_value(t: &Recovery, row: usize) -> u8 {
    [
        t.black_pulses,
        t.light_halves,
        t.dark_halves,
        t.groups,
        t.tile_edge,
        u8::from(t.keep_paths),
    ][row]
}
fn tuning_assign(t: &mut Recovery, row: usize, value: u8) {
    match row {
        0 => t.black_pulses = value,
        1 => t.light_halves = value,
        2 => t.dark_halves = value,
        3 => t.groups = value,
        4 => t.tile_edge = value,
        _ => t.keep_paths = value != 0,
    }
}
fn tuning_index(t: &Recovery, row: usize) -> usize {
    TUNING[row]
        .values
        .iter()
        .position(|&v| v == tuning_value(t, row))
        .unwrap_or(TUNING[row].values.len() - 1)
}
fn save_custom(tuning: &Recovery) {
    let mut config = display_config::display_config_get();
    let editing = config.graphics == 3;
    if !editing
        && config.custom_saved
        && config.custom != *tuning
        // SAFETY: the title, question and replacement action are static C strings.
        && !unsafe {
            menu_confirm(
                c"CUSTOM GRAPHICS".as_ptr(),
                c"REPLACE SAVED CUSTOM?".as_ptr(),
                c"REPLACE".as_ptr(),
            )
        }
    {
        return;
    }
    let base = if editing {
        config.custom_base
    } else {
        config.graphics
    };
    // SAFETY: the serializer reads the borrowed tuning into its own byte array before committing.
    if unsafe { settings_ui_save_recovery(tuning, base) } != 0 {
        notice(c"COULD NOT SAVE SETTING", c"PREVIOUS VALUE KEPT");
        return;
    }
    config.custom = *tuning;
    config.custom_base = base;
    config.custom_saved = true;
    // SAFETY: the display owner provides an initialized local copy with the new custom values.
    unsafe {
        display_config::display_config_set(&config);
    }
    save_global(GRAPHICS, 3);
}
fn edit_tuning(tuning: &Recovery, index: usize) {
    let row = &TUNING[index];
    let mut current = tuning_index(tuning, index) as u32;
    let mut options = [ptr::null(); 5];
    for (i, label) in row.labels.iter().enumerate() {
        options[i] = label.as_ptr();
    }
    // SAFETY: the option prefix was filled from the static tuning row labels.
    let choice = unsafe {
        choose(
            row.name,
            &options[..row.labels.len()],
            &mut current,
            ptr::null_mut(),
        )
    };
    if choice < 0 || row.values[choice as usize] == tuning_value(tuning, index) {
        return;
    }
    let mut next = *tuning;
    tuning_assign(&mut next, index, row.values[choice as usize]);
    save_custom(&next);
}
pub(super) fn recovery_settings() {
    let mut selected = 0;
    while !screen_failed() {
        let config = display_config::display_config_get();
        // SAFETY: config lives throughout this iteration. A non-null profile is static or borrows its custom field.
        let Some(tuning) = (unsafe { display_config::display_config_recovery(&config).as_ref() })
        else {
            return;
        };
        let mut labels: [Label; 7] = core::array::from_fn(|_| Label::new());
        for i in 0..6 {
            let row = &TUNING[i];
            let _ = write!(
                labels[i],
                "{}: {}",
                text(row.name),
                text(row.labels[tuning_index(tuning, i)])
            );
        }
        let _ = write!(
            labels[6],
            "RESET TO {}",
            text(GRAPHICS.label(config.custom_base))
        );
        let items = labels.each_ref().map(Label::ptr);
        // SAFETY: the displayed labels keep their terminated storage through this modal interaction.
        let choice = unsafe {
            choose(
                c"RECOVERY TUNING",
                &items[..6 + usize::from(config.graphics == 3)],
                &mut selected,
                ptr::null_mut(),
            )
        };
        if choice < 0 {
            return;
        }
        if choice == 6 {
            if save_global(GRAPHICS, config.custom_base) {
                selected = 0;
            }
            continue;
        }
        edit_tuning(tuning, choice as usize);
    }
}
