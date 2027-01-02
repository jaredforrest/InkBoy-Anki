//! Saved game selection and start choices.
use crate::device_status::screen_failed;
use core::{
    ffi::{CStr, c_char, c_int},
    ptr,
};

unsafe extern "C" {
    fn menu_select_rows(
        title: *const c_char,
        subtitle: *const c_char,
        rows: crate::menu_transfer::MenuRows,
        selected: *mut u32,
        direction: *mut c_int,
    ) -> c_int;
    safe fn game_session_load_checkpoint() -> bool;
    safe fn save_ui_open_load() -> bool;
    fn video_ui_open_game();
    fn game_storage_list(
        entries: *mut GameEntry,
        capacity: usize,
        count: *mut usize,
        truncated: *mut bool,
    ) -> c_int;
    fn menu_notice(title: *const c_char, line1: *const c_char, line2: *const c_char);
    fn input_wait_controller() -> bool;
    fn input_mapping_valid() -> bool;
    fn input_calibrate() -> bool;
}

#[repr(C)]
pub struct GameEntry {
    name: [c_char; 256],
}
crate::target_abi::layout!(GameEntry, GAME_ENTRY_T_SIZE, GAME_ENTRY_T_ALIGN,
    name => GAME_ENTRY_T_name,
);

const CAPACITY: usize = 64;

unsafe fn list_games(games: *mut GameEntry) -> Option<(usize, bool)> {
    let mut count = 0;
    let mut truncated = false;
    // SAFETY: The caller reserves CAPACITY writable entries and both return slots are independent.
    let error = unsafe { game_storage_list(games, CAPACITY, &mut count, &mut truncated) };
    if error != 0 || count == 0 || count > CAPACITY {
        // SAFETY: Every notice argument is a static terminated string.
        unsafe {
            menu_notice(
                if error != 0 {
                    c"CARD ERROR".as_ptr()
                } else {
                    c"NO GAMES".as_ptr()
                },
                c"PUT GB FILES IN CARD /ROMS".as_ptr(),
                c"POWER OFF BEFORE REMOVING CARD".as_ptr(),
            )
        };
        return None;
    }
    Some((count, truncated))
}

fn game_labels(
    games: &[GameEntry],
    current: &CStr,
    items: &mut [*const c_char; CAPACITY + 1],
) -> Option<u32> {
    items[0] = c"\x1bBACK".as_ptr();
    let mut selected = 1;
    for (index, game) in games.iter().enumerate() {
        items[index + 1] = game.name.as_ptr();
        let end = game.name.iter().position(|&ch| ch == 0)?;
        if game.name[..end]
            .iter()
            .map(|&ch| ch as u8)
            .eq(current.to_bytes().iter().copied())
        {
            selected = (index + 1) as u32;
        }
    }
    Some(selected)
}

/// # Safety
/// games must hold 64 writable entries disjoint from current, a terminated title.
/// Callbacks must keep the list stable and never retain borrowed entry pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_select_game(
    games: *mut GameEntry,
    current: *const c_char,
    load: unsafe extern "C" fn(*const GameEntry) -> bool,
    choose: unsafe extern "C" fn() -> bool,
    cancel: unsafe extern "C" fn(),
) -> bool {
    // SAFETY: The selection caller supplies exclusive storage for the entire game list.
    let Some((count, truncated)) = (unsafe { list_games(games) }) else {
        return false;
    };
    // SAFETY: The successful list call initialized count entries and checked the capacity.
    let games = unsafe { core::slice::from_raw_parts(games, count) };
    // SAFETY: The current game name is terminated and remains unchanged until loading begins.
    let current = unsafe { CStr::from_ptr(current) };
    let mut items = [ptr::null(); CAPACITY + 1];
    let Some(mut selected) = game_labels(games, current, &mut items) else {
        return false;
    };
    loop {
        // SAFETY: The labels are terminated, count includes BACK and selected is an exclusive output.
        let choice = unsafe {
            menu_select_rows(
                c"GAMES".as_ptr(),
                if truncated {
                    c"FIRST 64 FILES /ROMS".as_ptr()
                } else {
                    c"SD CARD /ROMS".as_ptr()
                },
                crate::menu_transfer::MenuRows::prefix(items.as_ptr(), (count + 1) as u32),
                &mut selected,
                ptr::null_mut(),
            )
        };
        if choice <= 0 || choice as usize > count {
            return false;
        }
        // SAFETY: The game picker owns foreground input and calibrates only a connected controller.
        if !unsafe { input_wait_controller() && (input_mapping_valid() || input_calibrate()) } {
            return false;
        }
        // SAFETY: The checked index selects a live entry borrowed only for this synchronous load.
        if unsafe { load(&games[choice as usize - 1]) } {
            // SAFETY: The preceding load succeeded and established the game expected by choose.
            if unsafe { choose() } {
                return true;
            }
            // SAFETY: Cancellation applies to the current load after the choice was declined.
            unsafe {
                cancel();
            }
            continue;
        }
        if screen_failed() {
            return false;
        }
    }
}

mod start;
pub use start::{SavedGame, choose_game_start};
