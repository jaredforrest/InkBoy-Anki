//! Save and restore policy for the current game. Emulator task locking and
//! PSRAM snapshots are performed by the existing real-time game worker.
use crate::game_selection::GameEntry;
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
};
const NOT_FOUND: c_int = 0x105;
const MAX_SLOT: u32 = 3;
fn session_ready() -> bool {
    // SAFETY: The game task queries session state before borrowing any checkpoint buffers.
    unsafe { game_session_ready() }
}

unsafe extern "C" {
    fn game_session_ready() -> bool;
    fn game_session_name() -> *const c_char;
    fn inkboy_game_state_dirty() -> bool;
    fn inkboy_game_mark_dirty(dirty: bool);
    safe fn inkboy_game_persist() -> bool;
    fn inkboy_game_write_state(slot: u32) -> c_int;
    fn inkboy_game_read_state(slot: u32) -> c_int;
    fn game_session_slot_exists(slot: u32, exists: *mut bool) -> c_int;
    fn menu_notice(title: *const c_char, first: *const c_char, second: *const c_char);
    fn game_storage_read(entry: *const GameEntry, rom: *mut *mut u8, size: *mut usize) -> c_int;
    fn game_storage_load_save(
        entry: *const GameEntry,
        rom: *const u8,
        rom_size: usize,
        data: *mut u8,
        capacity: usize,
        loaded: *mut usize,
    ) -> c_int;
    fn gb_emulator_rom_save_size(rom: *const u8, size: usize) -> usize;
    fn heap_caps_malloc(size: usize, caps: u32) -> *mut c_void;
    fn heap_caps_free(memory: *mut c_void);
    fn inkboy_game_install(
        entry: *const GameEntry,
        rom: *mut u8,
        rom_size: usize,
        save: *mut u8,
        save_size: usize,
        snapshot: *mut u8,
        have_save: bool,
        loaded: usize,
    ) -> bool;

}
fn notice(title: &CStr, first: &CStr, second: &CStr) {
    // SAFETY: All notice fields are terminated and borrowed only for synchronous rendering.
    unsafe {
        menu_notice(title.as_ptr(), first.as_ptr(), second.as_ptr());
    }
}
fn save_checkpoint() -> bool {
    // SAFETY: The app task checks dirty state only for an installed game between playback intervals.
    if !session_ready() || !unsafe { inkboy_game_state_dirty() } {
        return true;
    }
    // SAFETY: The paused app owns checkpoint slot zero and the worker has drained battery writes.
    if unsafe { inkboy_game_write_state(0) } != 0 {
        return false;
    }
    // SAFETY: Clear the app-owned dirty flag only after a successful slot-zero write.
    unsafe {
        inkboy_game_mark_dirty(false);
    }
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_ensure_saved() -> bool {
    if !session_ready() || (inkboy_game_persist() && save_checkpoint()) {
        return true;
    }
    notice(
        c"SAVE ERROR",
        c"PROGRESS IS STILL IN MEMORY",
        c"CHECK CARD / CHOOSE AGAIN TO RETRY",
    );
    false
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_load_checkpoint() -> bool {
    load(0)
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_has_slot(slot: u32) -> bool {
    let mut exists = false;
    // SAFETY: exists is an exclusive bool output and the worker validates the slot.
    unsafe { game_session_slot_exists(slot, &mut exists) == 0 && exists }
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_save_slot(slot: u32) -> bool {
    if !(1..=MAX_SLOT).contains(&slot) || !session_ready() {
        return false;
    }
    if !inkboy_game_persist() {
        notice(
            c"SAVE ERROR",
            c"PROGRESS IS STILL IN MEMORY",
            c"CHECK CARD / RETRY",
        );
        return false;
    }
    // SAFETY: The app has checked readiness and slot bounds and persisted battery data.
    if unsafe { inkboy_game_write_state(slot) } != 0 {
        notice(
            c"SAVE ERROR",
            c"SLOT COULD NOT BE SAVED",
            c"CHECK CARD / RETRY",
        );
        return false;
    }
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_load_slot(slot: u32) -> bool {
    if !(1..=MAX_SLOT).contains(&slot) || !session_ready() {
        return false;
    }
    load(slot)
}
fn load(slot: u32) -> bool {
    if !inkboy_game_persist() {
        notice(
            c"SAVE ERROR",
            c"PROGRESS IS STILL IN MEMORY",
            c"CHECK CARD / RETRY FROM HOME",
        );
        return false;
    }
    // SAFETY: load receives checkpoint zero or a validated manual slot after battery persistence.
    let error = unsafe { inkboy_game_read_state(slot) };
    if error != 0 {
        notice(
            c"LOAD ERROR",
            if error != NOT_FOUND {
                c"SAVED STATE COULD NOT BE LOADED"
            } else if slot == 0 {
                c"NO SAVED STATE FOR THIS GAME"
            } else {
                c"SLOT IS EMPTY"
            },
            c"CURRENT GAME KEPT",
        );
        return false;
    }
    // SAFETY: Restore completed and the app alone updates its paused game's dirty flag.
    unsafe {
        inkboy_game_mark_dirty(slot != 0);
    }
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_save_state() {
    // SAFETY: The save command runs on the application task between playback intervals.
    unsafe {
        inkboy_game_mark_dirty(true);
    }
    if game_session_ensure_saved() {
        // SAFETY: The current name remains terminated and stable throughout this modal confirmation.
        unsafe {
            menu_notice(
                c"GAME SAVED".as_ptr(),
                c"CHECKPOINT SAVED TO SD CARD".as_ptr(),
                game_session_name(),
            );
        }
    }
}

mod install;
pub use install::inkboy_game_load;
