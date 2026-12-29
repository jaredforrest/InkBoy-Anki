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
    unsafe {
        host_fakes_reset();
        host_panel_reset();
    }
    fake_gb_reset();
    fake_storage_reset();
}
pub fn autorun() {
    unsafe {
        ptr::copy_nonoverlapping(
            c"game_save".as_ptr(),
            (&raw mut host_task_autorun_name).cast(),
            10,
        )
    }
}
pub fn load(name: &CStr) -> bool {
    let mut entry: GameEntry = unsafe { std::mem::zeroed() };
    let bytes = name.to_bytes_with_nul();
    assert!(bytes.len() <= size_of::<GameEntry>());
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), (&raw mut entry).cast(), bytes.len());
        inkboy_game_load(&entry)
    }
}
pub fn start(name: &CStr, size: usize) {
    reset();
    autorun();
    assert!(game_session_start());
    unsafe {
        fake_storage.rom_size = size;
        fake_gb.save_size = 16;
        fake_gb.rom_save_size = 16;
    }
    assert!(load(name) && game_session_ready());
}
