//! Menus for loading and saving emulator state slots.
use core::{
    ffi::{c_char, c_int},
    ptr,
};

const SLOTS: usize = 3;
unsafe extern "C" {
    fn game_session_name() -> *const c_char;
    fn game_session_slot_exists(slot: u32, exists: *mut bool) -> c_int;
    fn game_session_save_slot(slot: u32) -> bool;
    fn game_session_load_slot(slot: u32) -> bool;
    fn game_session_ensure_saved() -> bool;
    fn menu_choose(
        title: *const c_char,
        subtitle: *const c_char,
        items: *const *const c_char,
        count: u32,
        selected: *mut u32,
        direction: *mut c_int,
    ) -> c_int;
    fn menu_notice(title: *const c_char, line1: *const c_char, line2: *const c_char);
    fn menu_confirm(title: *const c_char, question: *const c_char, action: *const c_char) -> bool;
    fn video_ui_open_game();
}

fn label(dst: &mut [u8], prefix: &[u8], slot: usize, suffix: &[u8]) {
    let index = prefix.len();
    dst[..index].copy_from_slice(prefix);
    dst[index] = b'0' + slot as u8;
    dst[index + 1..index + 1 + suffix.len()].copy_from_slice(suffix);
}

fn use_slot(index: usize, loading: bool, state: Result<bool, c_int>) -> Option<bool> {
    let Ok(occupied) = state else {
        unsafe {
            menu_notice(
                c"SLOT ERROR".as_ptr(),
                c"COULD NOT READ SAVE SLOT".as_ptr(),
                c"CHECK CARD / RETRY".as_ptr(),
            );
        }
        return Some(false);
    };
    if loading && !occupied {
        unsafe {
            menu_notice(
                c"EMPTY SLOT".as_ptr(),
                c"THERE IS NO STATE HERE".as_ptr(),
                c"CHOOSE AN OCCUPIED SLOT".as_ptr(),
            );
        }
        return None;
    }
    if loading {
        if !unsafe {
            menu_confirm(
                c"LOAD STATE".as_ptr(),
                c"REPLACE CURRENT PROGRESS?".as_ptr(),
                c"LOAD STATE".as_ptr(),
            )
        } {
            return None;
        }
        return Some(unsafe { game_session_load_slot(index as u32 + 1) });
    }
    if occupied
        && !unsafe {
            menu_confirm(
                c"OVERWRITE SLOT".as_ptr(),
                c"REPLACE THIS SAVED STATE?".as_ptr(),
                c"OVERWRITE".as_ptr(),
            )
        }
    {
        return None;
    }
    if unsafe { game_session_save_slot(index as u32 + 1) } {
        let mut title = [0u8; 16];
        label(&mut title, b"SLOT ", index + 1, b"");
        unsafe {
            menu_notice(
                c"GAME SAVED".as_ptr(),
                title.as_ptr().cast(),
                c"STATE SAVED TO SD CARD".as_ptr(),
            );
        }
        return Some(true);
    }
    Some(false)
}

#[unsafe(no_mangle)]
pub extern "C" fn inkboy_save_ui_choose_slot(loading: bool) -> bool {
    let mut labels = [[0u8; 32]; SLOTS];
    let mut items = [ptr::null(); SLOTS + 1];
    let mut slots = [Ok(false); SLOTS];
    for i in 0..SLOTS {
        let mut occupied = false;
        let error = unsafe { game_session_slot_exists(i as u32 + 1, &mut occupied) };
        slots[i] = if error == 0 { Ok(occupied) } else { Err(error) };
        let suffix: &[u8] = match slots[i] {
            Err(_) => b" - UNAVAILABLE",
            Ok(true) => b" - OCCUPIED",
            Ok(false) => b" - EMPTY",
        };
        label(
            &mut labels[i],
            if loading {
                b"LOAD SLOT "
            } else {
                b"SAVE SLOT "
            },
            i + 1,
            suffix,
        );
        items[i] = labels[i].as_ptr().cast();
    }
    items[SLOTS] = c"\x1bBACK".as_ptr();
    let mut selected = 0;
    loop {
        let choice = unsafe {
            menu_choose(
                if loading {
                    c"LOAD STATE".as_ptr()
                } else {
                    c"SAVE STATE".as_ptr()
                },
                game_session_name(),
                items.as_ptr(),
                items.len() as u32,
                &mut selected,
                ptr::null_mut(),
            )
        };
        if choice < 0 || choice as usize >= SLOTS {
            return false;
        }
        let index = choice as usize;
        if let Some(result) = use_slot(index, loading, slots[index]) {
            return result;
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn save_ui_open_load() -> bool {
    inkboy_save_ui_choose_slot(true)
}
#[unsafe(no_mangle)]
pub extern "C" fn save_ui_open_game() -> bool {
    let items = [
        c"RESUME GAME".as_ptr(),
        c"SAVE STATE".as_ptr(),
        c"LOAD STATE".as_ptr(),
        c"VIDEO SETTINGS".as_ptr(),
        c"\x1bBACK".as_ptr(),
    ];
    let mut selected = 0;
    loop {
        let choice = unsafe {
            menu_choose(
                c"GAME".as_ptr(),
                game_session_name(),
                items.as_ptr(),
                items.len() as u32,
                &mut selected,
                ptr::null_mut(),
            )
        };
        match choice {
            i if i < 0 || i == 4 => return false,
            0 => return unsafe { game_session_ensure_saved() },
            1 => {
                inkboy_save_ui_choose_slot(false);
            }
            2 => {
                if save_ui_open_load() {
                    return true;
                }
            }
            3 => unsafe { video_ui_open_game() },
            _ => (),
        }
    }
}
