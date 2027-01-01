//! Every fixture has an isolated process and a single-threaded virtual RTOS.
use crate::{
    fake_game_storage::{fake_storage, fake_storage_reset},
    fake_gb_emulator::{fake_gb, fake_gb_reset},
};
use inkboy_core::{game_checkpoints::inkboy_game_load, game_selection::GameEntry, game_session::*};
use std::{
    ffi::{CStr, c_char},
    ptr,
};
unsafe extern "C" {
    pub static mut host_task_autorun_name: [c_char; 16];
    fn host_fakes_reset();
    fn host_panel_reset();
}
pub fn reset() {
    // SAFETY: No tasks run while this process resets its host and panel fixtures.
    unsafe {
        host_fakes_reset();
        host_panel_reset();
    }
    fake_gb_reset();
    fake_storage_reset();
}
pub fn autorun() {
    // SAFETY: The 10-byte terminated task name fits the distinct 16-byte host array.
    unsafe {
        ptr::copy_nonoverlapping(
            c"game_save".as_ptr(),
            (&raw mut host_task_autorun_name).cast(),
            10,
        )
    }
}
pub fn load(name: &CStr) -> bool {
    // SAFETY: GameEntry contains only a fixed array of C chars, for which zero is valid.
    let mut entry: GameEntry = unsafe { std::mem::zeroed() };
    let bytes = name.to_bytes_with_nul();
    assert!(bytes.len() <= size_of::<GameEntry>());
    // SAFETY: The checked name includes its terminator and the local entry is live through load.
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), (&raw mut entry).cast(), bytes.len());
        inkboy_game_load(&entry)
    }
}
pub fn start(name: &CStr, size: usize) {
    reset();
    autorun();
    assert!(game_session_start());
    // SAFETY: Only the virtual scheduler thread configures these storage sizes before loading.
    unsafe {
        fake_storage.rom_size = size;
        fake_gb.save_size = 16;
        fake_gb.rom_save_size = 16;
    }
    assert!(load(name) && game_session_ready());
}
