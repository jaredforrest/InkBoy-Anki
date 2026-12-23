//! Home menu and transitions between emulator, Anki, settings and power.
use core::{
    ffi::{c_char, c_int},
    ptr,
};
unsafe extern "C" {
    fn game_session_ready() -> bool;
    fn game_session_name() -> *const c_char;
    fn menu_choose(
        title: *const c_char,
        subtitle: *const c_char,
        items: *const *const c_char,
        count: u32,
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
    fn screen_failed() -> bool;
    fn screen_close() -> bool;
    fn input_wait_controller() -> bool;
    fn input_wait_release();
    fn input_clear_events();
    fn game_session_play() -> u32;
    fn game_session_ensure_saved() -> bool;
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
    while !unsafe { screen_failed() } {
        let ready = unsafe { game_session_ready() };
        let visible = if ready { &items[..] } else { &items[1..] };
        let mut choice = unsafe {
            menu_choose(
                c"HOME".as_ptr(),
                if ready {
                    game_session_name()
                } else {
                    c"CHOOSE A GAME TO START".as_ptr()
                },
                visible.as_ptr(),
                visible.len() as u32,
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
        let mut play = match choice {
            0 => unsafe { save_ui_open_game() },
            1 => unsafe { game_session_select() },
            2 => {
                if unsafe { game_session_suspend_for_anki() } {
                    unsafe {
                        anki_standalone_open();
                        game_session_resume_after_anki();
                    }
                }
                false
            }
            3 => {
                unsafe {
                    settings_ui_open();
                }
                false
            }
            4 => {
                unsafe {
                    power_off();
                }
                false
            }
            _ => false,
        };
        while play && !unsafe { screen_failed() } && unsafe { input_wait_controller() } {
            if !unsafe { screen_close() } {
                break;
            }
            unsafe {
                input_wait_release();
                input_clear_events();
                game_session_play();
            }
            if unsafe { screen_failed() } || !unsafe { game_session_ensure_saved() } {
                break;
            }
            selected = 0;
            play = unsafe { save_ui_open_game() };
        }
    }
}
