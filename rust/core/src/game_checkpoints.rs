//! Save and restore policy for the current game. Emulator task locking and
//! PSRAM snapshots are performed by the existing real-time game worker.
use crate::game_selection::GameEntry;
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
};
const NOT_FOUND: c_int = 0x105;
const MAX_SLOT: u32 = 3;
unsafe extern "C" {
    fn game_session_ready() -> bool;
    fn game_session_name() -> *const c_char;
    fn inkboy_game_state_dirty() -> bool;
    fn inkboy_game_mark_dirty(dirty: bool);
    fn inkboy_game_persist() -> bool;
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
    unsafe {
        menu_notice(title.as_ptr(), first.as_ptr(), second.as_ptr());
    }
}
fn save_checkpoint() -> bool {
    if !unsafe { game_session_ready() } || !unsafe { inkboy_game_state_dirty() } {
        return true;
    }
    if unsafe { inkboy_game_write_state(0) } != 0 {
        return false;
    }
    unsafe {
        inkboy_game_mark_dirty(false);
    }
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_ensure_saved() -> bool {
    if !unsafe { game_session_ready() } || (unsafe { inkboy_game_persist() } && save_checkpoint()) {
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
    unsafe { game_session_slot_exists(slot, &mut exists) == 0 && exists }
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_save_slot(slot: u32) -> bool {
    if !(1..=MAX_SLOT).contains(&slot) || !unsafe { game_session_ready() } {
        return false;
    }
    if !unsafe { inkboy_game_persist() } {
        notice(
            c"SAVE ERROR",
            c"PROGRESS IS STILL IN MEMORY",
            c"CHECK CARD / RETRY",
        );
        return false;
    }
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
    if !(1..=MAX_SLOT).contains(&slot) || !unsafe { game_session_ready() } {
        return false;
    }
    load(slot)
}
fn load(slot: u32) -> bool {
    if !unsafe { inkboy_game_persist() } {
        notice(
            c"SAVE ERROR",
            c"PROGRESS IS STILL IN MEMORY",
            c"CHECK CARD / RETRY FROM HOME",
        );
        return false;
    }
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
    unsafe {
        inkboy_game_mark_dirty(slot != 0);
    }
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_save_state() {
    unsafe {
        inkboy_game_mark_dirty(true);
    }
    if game_session_ensure_saved() {
        unsafe {
            menu_notice(
                c"GAME SAVED".as_ptr(),
                c"CHECKPOINT SAVED TO SD CARD".as_ptr(),
                game_session_name(),
            );
        }
    }
}

struct Allocation(*mut u8);
impl Allocation {
    fn new(size: usize) -> Self {
        Self(if size == 0 {
            ptr::null_mut()
        } else {
            unsafe { heap_caps_malloc(size, (1 << 10) | (1 << 2)) }.cast()
        })
    }
    fn take(mut self) -> *mut u8 {
        core::mem::replace(&mut self.0, ptr::null_mut())
    }
}
impl Drop for Allocation {
    fn drop(&mut self) {
        unsafe {
            heap_caps_free(self.0.cast());
        }
    }
}
/// # Safety
/// Entry must identify a valid game and remain readable throughout the switch.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_game_load(entry: *const GameEntry) -> bool {
    if !game_session_ensure_saved() {
        return false;
    }
    let mut rom = Allocation(ptr::null_mut());
    let mut rom_size = 0;
    let error = unsafe { game_storage_read(entry, &mut rom.0, &mut rom_size) };
    if error != 0 {
        notice(
            c"ROM ERROR",
            if error == 0x106 {
                c"UNSUPPORTED OR INVALID CARTRIDGE"
            } else {
                c"CANNOT READ ROM FROM CARD"
            },
            c"DMG / DUAL MODE UP TO 2 MB",
        );
        return false;
    }
    let save_size = unsafe { gb_emulator_rom_save_size(rom.0, rom_size) };
    let save = Allocation::new(save_size);
    let snapshot = Allocation::new(save_size);
    let mut loaded = 0;
    let mut have_save = false;
    if save_size != 0 {
        let error = if save.0.is_null() || snapshot.0.is_null() {
            0x101
        } else {
            unsafe {
                game_storage_load_save(entry, rom.0, rom_size, save.0, save_size, &mut loaded)
            }
        };
        have_save = error == 0;
        if error != 0 && error != NOT_FOUND {
            notice(
                c"SAVE ERROR",
                c"EXISTING SAVE IS UNREADABLE",
                c"SAVE FILE WAS NOT OVERWRITTEN",
            );
            return false;
        }
    }
    // The emulator worker takes ownership only after all allocation and file
    // checks succeed. Until then, the previous game and save remain intact.
    let ok = unsafe {
        inkboy_game_install(
            entry,
            rom.take(),
            rom_size,
            save.take(),
            save_size,
            snapshot.take(),
            have_save,
            loaded,
        )
    };
    if !ok {
        notice(
            c"ROM ERROR",
            c"CARTRIDGE COULD NOT START",
            c"CHOOSE ANOTHER GAME",
        );
    }
    ok
}
