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
    // SAFETY: This scenario observes card writes only after synchronous save completion.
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
    // SAFETY: The single test thread injects the live state before driving checkpoint operations.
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
    // SAFETY: Dirty state and failure flags are changed between simulated scheduler steps.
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
    suspend_resume();
    0
}

fn suspend_resume() {
    use inkboy_core::game_session::{
        game_session_ready, game_session_resume_after_anki as resume,
        game_session_suspend_for_anki as suspend,
    };
    // A cancelled selection must not restore stale state or issue another save.
    assert!(suspend());
    resume();
    assert!(!game_session_ready());
    assert!(session::load(c"test.gb"));
    // SAFETY: The emulator and persisted snapshot belong to this isolated checkpoint test.
    unsafe {
        gb.live_state[0] = 42;
        mark(true);
        card.save_state_error = -1;
        assert!(!suspend() && dirty() && game_session_ready());
        card.save_state_error = 0;
        assert!(game_session_ensure_saved() && card.disk_state[0] == 42);
        host_heap_fail_all = true;
        assert!(!suspend() && game_session_ready());
        host_heap_fail_all = false;
        gb.state_copy_fails = true;
        assert!(!suspend() && game_session_ready());
        gb.state_copy_fails = false;
        let calls = gb.init_calls;
        resume();
        assert!(gb.init_calls == calls);
        assert!(suspend());
        gb.live_state[0] = 0;
        resume();
        resume();
        assert!(game_session_ready() && gb.live_state[0] == 42 && gb.init_calls == calls + 1);
        assert!(suspend());
        gb.state_load_fails = true;
        resume();
        assert!(!game_session_ready() && card.disk_state[0] == 42 && host_mutexes_held == 0);
    }
}
