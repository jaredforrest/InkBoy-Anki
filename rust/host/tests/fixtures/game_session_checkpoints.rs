#[path = "support/session.rs"]
mod session;
use crate::{
    fake_game_storage::fake_storage as card, fake_gb_emulator::fake_gb as gb,
    fake_menu::fake_menu_notices,
};
use inkboy_core::{
    game_checkpoints::*,
    game_session::{fixtures::*, inkboy_game_mark_dirty as mark, inkboy_game_state_dirty as dirty},
};
unsafe extern "C" {
    static mut host_heap_fail_all: bool;
    static mut host_mutexes_held: u32;
}
fn checkpoint_failures() {
    unsafe {
        assert!(game_session_ensure_saved() && card.state_writes == 0);
        gb.live_state[0] = 17;
        mark(true);
        host_heap_fail_all = true;
        assert!(!game_session_ensure_saved() && dirty() && card.state_writes == 0);
        host_heap_fail_all = false;
        gb.state_copy_fails = true;
        assert!(!game_session_ensure_saved() && dirty() && card.state_writes == 0);
        gb.state_copy_fails = false;
        card.save_state_error = -1;
        assert!(!game_session_ensure_saved() && dirty() && card.state_writes == 1);
        card.save_state_error = 0;
        assert!(
            game_session_ensure_saved()
                && !dirty()
                && card.disk_state[0] == 17
                && card.state_writes == 2
        );
        assert!(game_session_ensure_saved() && card.state_writes == 2);
    }
}
fn load_failures() {
    unsafe {
        gb.live_state[0] = 91;
        mark(true);
        card.load_state_error = 0x105;
        assert!(!game_session_load_checkpoint() && gb.live_state[0] == 91 && dirty());
        card.load_state_error = 0;
        gb.state_load_fails = true;
        assert!(!game_session_load_checkpoint() && gb.live_state[0] == 91 && dirty());
        gb.state_load_fails = false;
        assert!(
            game_session_load_checkpoint()
                && gb.live_state[0] == 17
                && !dirty()
                && card.state_writes == 2
        );
        assert!(game_session_ensure_saved() && card.state_writes == 2);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    session::start(c"test.gb", 32768);
    checkpoint_failures();
    load_failures();
    mark(true);
    unsafe {
        gb.save_dirty = true;
        card.save_error = -1;
        assert!(!game_session_ensure_saved() && dirty() && card.state_writes == 2);
        gb.save_dirty = false;
        card.save_error = 0;
        assert!(game_session_ensure_saved() && card.state_writes == 3);
        clear_ready();
        mark(true);
        assert!(game_session_ensure_saved() && card.state_writes == 3);
        assert!(host_mutexes_held == 0 && card.state_reads == 3 && fake_menu_notices == 6);
    }
    0
}
