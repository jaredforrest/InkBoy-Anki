//! Saved game selection and start choices.
use core::{
    ffi::{CStr, c_char, c_int},
    ptr,
};

unsafe extern "C" {
    fn menu_choose(
        title: *const c_char,
        subtitle: *const c_char,
        items: *const *const c_char,
        count: u32,
        selected: *mut u32,
        direction: *mut c_int,
    ) -> c_int;
    fn game_session_load_checkpoint() -> bool;
    fn save_ui_open_load() -> bool;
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
    fn screen_failed() -> bool;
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
    let error = unsafe { game_storage_list(games, CAPACITY, &mut count, &mut truncated) };
    if error != 0 || count == 0 || count > CAPACITY {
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

/// # Safety
/// The names and callback functions must remain valid for the selection loop.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_select_game(
    games: *mut GameEntry,
    current: *const c_char,
    load: unsafe extern "C" fn(*const GameEntry) -> bool,
    choose: unsafe extern "C" fn() -> bool,
    cancel: unsafe extern "C" fn(),
) -> bool {
    let Some((count, truncated)) = (unsafe { list_games(games) }) else {
        return false;
    };
    let games = unsafe { core::slice::from_raw_parts(games, count) };
    let current = unsafe { CStr::from_ptr(current) };
    let mut items = [ptr::null(); CAPACITY + 1];
    items[0] = c"\x1bBACK".as_ptr();
    let mut selected = 1;
    for (index, game) in games.iter().enumerate() {
        items[index + 1] = game.name.as_ptr();
        if unsafe { CStr::from_ptr(game.name.as_ptr()) } == current {
            selected = (index + 1) as u32;
        }
    }
    loop {
        let choice = unsafe {
            menu_choose(
                c"GAMES".as_ptr(),
                if truncated {
                    c"FIRST 64 FILES /ROMS".as_ptr()
                } else {
                    c"SD CARD /ROMS".as_ptr()
                },
                items.as_ptr(),
                (count + 1) as u32,
                &mut selected,
                ptr::null_mut(),
            )
        };
        if choice <= 0 || choice as usize > count {
            return false;
        }
        if !unsafe { input_wait_controller() } {
            return false;
        }
        if !unsafe { input_mapping_valid() } && !unsafe { input_calibrate() } {
            return false;
        }
        if unsafe { load(&games[choice as usize - 1]) } {
            if unsafe { choose() } {
                return true;
            }
            unsafe {
                cancel();
            }
            continue;
        }
        if unsafe { screen_failed() } {
            return false;
        }
    }
}

mod start;
pub use start::inkboy_choose_game_start;
