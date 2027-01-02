//! Home menu and transitions between emulator, Anki, settings and power.
use crate::device_status::screen_failed;
use core::{
    ffi::{c_char, c_int},
    ptr,
};
unsafe extern "C" {
    fn game_session_ready() -> bool;
    fn game_session_name() -> *const c_char;
    fn menu_select_rows(
        title: *const c_char,
        subtitle: *const c_char,
        rows: crate::menu_transfer::MenuRows,
        selected: *mut u32,
        direction: *mut c_int,
    ) -> c_int;
    fn save_ui_open_game() -> bool;
    fn game_session_select() -> bool;
    fn game_session_suspend_for_anki() -> bool;
    fn game_session_resume_after_anki();
    fn anki_standalone_open();
    fn settings_ui_open();
    fn power_off();
    fn screen_close() -> bool;
    fn input_wait_controller() -> bool;
    fn input_wait_release();
    fn input_clear_events();
    fn game_session_play() -> u32;
    fn game_session_ensure_saved() -> bool;
}

fn choose_action(choice: i32) -> bool {
    match choice {
        // SAFETY: Resume enters the save menu from the player task that owns the current session.
        0 => unsafe { save_ui_open_game() },
        // SAFETY: The home task has exclusive access to the session during selection.
        1 => unsafe { game_session_select() },
        2 => {
            // SAFETY: The session owner suspends gameplay before giving storage to the reviewer.
            if unsafe { game_session_suspend_for_anki() } {
                // SAFETY: A successful suspension retains no game access while the standalone reviewer runs.
                unsafe {
                    anki_standalone_open();
                    game_session_resume_after_anki();
                }
            }
            false
        }
        3 => {
            // SAFETY: The player delegates its display to settings synchronously while gameplay is paused.
            unsafe {
                settings_ui_open();
            }
            false
        }
        4 => {
            // SAFETY: The home task owns the session and can coordinate the shutdown sequence.
            unsafe {
                power_off();
            }
            false
        }
        _ => false,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn inkboy_player_loop() {
    let mut selected = 0;
    let items = [
        c"RESUME GAME".as_ptr(),
        c"GAMES".as_ptr(),
        c"ANKI".as_ptr(),
        c"SETTINGS".as_ptr(),
        c"POWER OFF".as_ptr(),
    ];
    while !screen_failed() {
        // SAFETY: The session owner samples readiness before choosing the visible home actions.
        let ready = unsafe { game_session_ready() };
        let visible = if ready { &items[..] } else { &items[1..] };
        // SAFETY: The item slice and selected slot remain live. The session retains the displayed game name.
        let mut choice = unsafe {
            menu_select_rows(
                c"HOME".as_ptr(),
                if ready {
                    game_session_name()
                } else {
                    c"CHOOSE A GAME TO START".as_ptr()
                },
                crate::menu_transfer::MenuRows::prefix(visible.as_ptr(), visible.len() as u32),
                &mut selected,
                ptr::null_mut(),
            )
        };
        if choice == -2 {
            break;
        }
        if choice >= 0 && !ready {
            choice += 1;
        }
        let mut play = choose_action(choice);
        // SAFETY: The foreground task can wait for input while the menu owns the screen.
        while play && !screen_failed() && unsafe { input_wait_controller() } {
            // SAFETY: The owner closes the menu display before handing control to gameplay.
            if !unsafe { screen_close() } {
                break;
            }
            // SAFETY: The same task clears stale input before starting the selected session.
            unsafe {
                input_wait_release();
                input_clear_events();
                game_session_play();
            }
            // SAFETY: Gameplay has returned to its owner and storage is still mounted for saving.
            if screen_failed() || !unsafe { game_session_ensure_saved() } {
                break;
            }
            selected = 0;
            // SAFETY: Successful save leaves the current game available to the blocking menu.
            play = unsafe { save_ui_open_game() };
        }
    }
}
