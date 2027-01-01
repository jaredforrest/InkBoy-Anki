use super::{
    CStr, Label, Write, display_config_get, display_preset_active_is_user,
    display_preset_active_label, display_preset_active_modified, menu_choose, ptr, screen_failed,
};

use super::actions::{load, restore, save_new, save_over};

fn subtitle(mode: u32, status: &Label) -> Label {
    let mut subtitle = Label::new();
    if status.used == 0 {
        let mut label = [0u8; 23];
        // SAFETY: The driver receives the exact writable capacity of the local label.
        unsafe {
            display_preset_active_label(mode, label.as_mut_ptr().cast(), label.len());
        }
        let _ = write!(
            subtitle,
            "ACTIVE: {}",
            CStr::from_bytes_until_nul(&label).unwrap_or(c"")
                .to_str()
                .unwrap_or("")
        );
    } else {
        let _ = write!(
            subtitle,
            "{}",
            status.as_c_str()
                .to_str()
                .unwrap_or("")
        );
    }
    subtitle
}

#[unsafe(no_mangle)]
pub extern "C" fn preset_ui_open() {
    let mut selected = 0;
    let mut status = Label::new();
    while !screen_failed() {
        let mode = display_config_get().mode;
        let subtitle = subtitle(mode, &status);
        let mut items = [
            c"LOAD PRESET".as_ptr(),
            c"SAVE AS NEW".as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
        ];
        let mut actions = [0, 1, 0, 0, 0];
        let mut count = 2;
        if display_preset_active_is_user(mode) && display_preset_active_modified(mode) {
            items[count] = c"SAVE".as_ptr();
            actions[count] = 2;
            count += 1;
        }
        items[count] = c"RESTORE DEFAULT".as_ptr();
        actions[count] = 3;
        count += 1;
        items[count] = c"\x1bBACK".as_ptr();
        actions[count] = 4;
        count += 1;
        // SAFETY: The option labels remain live and the selection output is exclusive until the menu returns.
        let choice = unsafe {
            menu_choose(
                c"PRESET".as_ptr(),
                subtitle.ptr(),
                items.as_ptr(),
                count as u32,
                &mut selected,
                ptr::null_mut(),
            )
        };
        if choice < 0 || choice as usize >= count || actions[choice as usize] == 4 {
            return;
        }
        status.reset();
        match actions[choice as usize] {
            0 => load(mode, &mut status),
            1 => save_new(mode, &mut status),
            2 => save_over(mode, &mut status),
            _ => restore(mode, &mut status),
        }
    }
}
