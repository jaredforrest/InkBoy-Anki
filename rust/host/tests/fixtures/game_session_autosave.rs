use crate::{
    fake_game_storage::{fake_storage as card, fake_storage_reset},
    fake_gb_emulator::{fake_gb as gb, fake_gb_reset},
};
use inkboy_core::game_session::fixtures::*;
use std::{
    ffi::{c_char, c_void},
    ptr,
};
unsafe extern "C" {
    fn host_fakes_reset();
    fn host_panel_reset();
    fn host_task_run(task: *mut c_void);
    static mut host_task_autorun_name: [c_char; 16];
}
fn coalesced() {
    assert_eq!(issue(), 1);
    // A second request arrives after wakeup, before the task claims the first.
    assert_eq!(issue(), 2);
    assert_eq!(claim(), Some(2));
    complete(2);
    assert_eq!(finished(2), Some(true));
    assert_eq!(claim(), None);
    assert!(game_session_save_idle());
}
fn retry() {
    // SAFETY: The scenario edits its own save buffer between synchronous autosave calls.
    unsafe {
        gb.live_save[0] = 1;
        gb.save_dirty = true;
        card.save_error = -1;
        assert!(process() == -1 && !gb.save_dirty && pending() && card.save_writes == 1);
        // Changing live memory must leave the pending snapshot untouched.
        gb.live_save = [9; 8192];
        card.save_error = 0;
        assert!(process() == 0 && !pending() && card.save_writes == 2);
        assert!(card.disk_save[0] == 1 && card.disk_save[1] == 0);
    }
}
fn replace() {
    // SAFETY: Only the virtual scheduler observes these save bytes and injected errors.
    unsafe {
        gb.live_save[0] = 4;
        gb.save_dirty = true;
        card.save_error = -1;
        assert!(process() == -1 && pending() && card.save_writes == 3);
        gb.live_save[0] = 7;
        gb.save_dirty = true;
        card.save_error = 0;
        assert!(process() == 0 && !pending() && card.save_writes == 4 && card.disk_save[0] == 7);
        gb.save_dirty = true;
        gb.save_copy_fails = true;
        assert!(process() == -1 && gb.save_dirty && !pending() && card.save_writes == 4);
        gb.save_copy_fails = false;
        assert!(
            process() == 0 && !gb.save_dirty && card.save_writes == 5 && card.disk_save[0] == 7
        );
        set_buffer(ptr::null_mut());
        assert!(process() == 0x103 && card.save_writes == 5);
    }
}
fn delivery() {
    assert!(start_writer());
    configure();
    // SAFETY: The test has exclusive access to both 8192-byte emulated save arrays.
    unsafe {
        gb.live_save = [0; 8192];
        gb.live_save[0] = 5;
        gb.save_dirty = true;
        let writes = card.save_writes;
        assert!(request() && request() && !game_session_save_idle());
        assert!(card.save_writes == writes);
        host_task_run(task());
        assert!(
            card.save_writes == writes + 1 && card.disk_save[0] == 5 && game_session_save_idle()
        );
        ptr::copy_nonoverlapping(
            c"game_save".as_ptr(),
            (&raw mut host_task_autorun_name).cast(),
            10,
        );
        gb.live_save[0] = 6;
        gb.save_dirty = true;
        card.save_error = -1;
        assert!(!inkboy_game_persist() && pending());
        card.save_error = 0;
        assert!(inkboy_game_persist() && card.disk_save[0] == 6 && !pending());
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut first = [0; 4];
    let mut replacement = [0; 4];
    // SAFETY: Reset the isolated scheduler before enabling any save callbacks.
    unsafe {
        host_fakes_reset();
        host_panel_reset();
        fake_gb_reset();
        fake_storage_reset();
        seed_writer();
        gb.save_size = 4;
        set_buffer(first.as_mut_ptr());
        coalesced();
        set_buffer(replacement.as_mut_ptr());
        gb.live_save[0] = 1;
        gb.save_dirty = true;
        assert_eq!(claim(), None);
        assert!(card.save_writes == 0);
    }
    retry();
    replace();
    delivery();
    0
}
