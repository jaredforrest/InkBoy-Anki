#[path = "support/session.rs"]
mod session;
use crate::{
    fake_game_storage::{fake_storage as card, game_storage_crc32},
    fake_gb_emulator::fake_gb as gb,
    fake_menu::fake_menu_notices,
};
use inkboy_core::game_session::{
    fixtures::*, game_session_name, game_session_ready, inkboy_game_mark_dirty,
    inkboy_game_state_dirty,
};
use std::ffi::CStr;
unsafe extern "C" {
    static mut host_heap_fail_hook: Option<extern "C" fn(usize, u32) -> bool>;
}
extern "C" fn fail(size: usize, _: u32) -> bool {
    size == 8192
}
fn blocked(scenario: u8) {
    let previous = cartridge();
    let buffer = writer();
    // SAFETY: The initial state byte belongs to the isolated emulator before loading.
    unsafe {
        gb.live_state[0] = 17;
        match scenario {
            1 => card.save_state_error = -1,
            2 => card.read_error = 0x106,
            3 => card.load_save_error = 0x109,
            4 => host_heap_fail_hook = Some(fail),
            _ => unreachable!(),
        }
        assert!(!session::load(c"second.gb") && gb.init_calls == 0 && game_session_ready());
        assert!(fake_menu_notices == 1);
        assert_eq!(cartridge(), previous);
        assert_eq!(CStr::from_ptr(game_session_name()), c"first.gb");
        assert_eq!(writer(), buffer);
        assert_eq!((buffer.1, buffer.2), (16, 16));
        assert_eq!(inkboy_game_state_dirty(), scenario == 1);
    }
}
fn switch(scenario: u8) {
    // SAFETY: This process selects the failure scenario before invoking the synchronous loader.
    unsafe {
        if scenario == 5 {
            card.load_save_error = 0x105
        }
        if scenario == 6 {
            gb.init_ok = false
        }
        let result = session::load(c"second.gb");
        let (ptr, capacity, size) = writer();
        assert!(gb.init_calls == 1 && !ptr.is_null() && capacity == 8192 && size == 8192);
        assert_eq!(CStr::from_ptr(game_session_name()), c"second.gb");
        let (rom, len, crc) = cartridge();
        assert_eq!(len, 32768);
        assert_eq!(crc, game_storage_crc32(rom, len));
        assert!(!inkboy_game_state_dirty());
        assert_eq!(result, scenario != 6);
        assert_eq!(game_session_ready(), result);
        if scenario == 0 || scenario == 5 {
            assert!(gb.live_save[0] == if scenario == 0 { 90 } else { 0 });
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let scenario = std::env::args().nth(1).unwrap().parse::<u8>().unwrap();
    session::start(c"first.gb", 16);
    assert_eq!(writer().2, 16);
    // SAFETY: Only this virtual machine owns the configured ROM length and load counters.
    unsafe {
        card.rom_size = 32768;
        gb.rom_save_size = 8192;
        gb.save_size = 8192;
        gb.init_calls = 0;
        card.save_fill = 90;
        fake_menu_notices = 0;
    }
    inkboy_game_mark_dirty(true);
    if (1..=4).contains(&scenario) {
        blocked(scenario)
    } else {
        switch(scenario)
    }
    0
}
