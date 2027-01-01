use super::{
    GameEntry, INVALID_ARG, INVALID_STATE, OK, TAG, c_int, c_void, esp_log_write, state_error,
    state_file_crc32, state_file_read, state_file_slot_exists, state_file_slot_read,
    state_file_slot_write, state_file_write, state_path,
};
use crate::game_transfer::RomIdentity;

/// # Safety
/// data has size readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_crc32(data: *const c_void, size: usize) -> u32 {
    // SAFETY: the bytewise CRC reads exactly size bytes without requiring word alignment.
    unsafe { state_file_crc32(data, size) }
}
/// # Safety
/// entry is initialized and data has size readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_save_state(
    entry: *const GameEntry,
    crc: u32,
    rom_size: u32,
    data: *const u8,
    size: usize,
) -> c_int {
    // SAFETY: the initialized catalog record is borrowed only while deriving its state path.
    let Some(path) = unsafe { entry.as_ref() }.and_then(state_path) else {
        return INVALID_STATE;
    };
    // SAFETY: path ends in NUL and the state encoder borrows the readable payload only during this call.
    let status = unsafe { state_file_write(path.as_ptr(), crc, rom_size, data, size) };
    if status == OK {
        // SAFETY: the static log format consumes one size_t supplied as usize.
        unsafe {
            esp_log_write(3, TAG.as_ptr(), c"STATE_WRITTEN,bytes,%zu".as_ptr(), size);
        }
    }
    state_error(status)
}
/// # Safety
/// entry is initialized and data has size writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_load_state(
    entry: *const GameEntry,
    crc: u32,
    rom_size: u32,
    data: *mut u8,
    size: usize,
) -> c_int {
    // SAFETY: the initialized catalog record is borrowed only while deriving its state path.
    let Some(path) = unsafe { entry.as_ref() }.and_then(state_path) else {
        return INVALID_STATE;
    };
    // SAFETY: the reader verifies the exact payload length before copying into the size-byte destination.
    let status = unsafe { state_file_read(path.as_ptr(), crc, rom_size, data, size) };
    if status == OK {
        // SAFETY: the static log format consumes one size_t supplied as usize.
        unsafe {
            esp_log_write(3, TAG.as_ptr(), c"STATE_LOADED,bytes,%zu".as_ptr(), size);
        }
    }
    state_error(status)
}
/// # Safety
/// entry is initialized and exists is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_has_state(
    entry: *const GameEntry,
    crc: u32,
    rom_size: u32,
    size: usize,
    exists: *mut bool,
) -> c_int {
    if exists.is_null() || size == 0 || size > 1024 * 1024 {
        return INVALID_ARG;
    }
    // SAFETY: slot zero uses the same entry and writable bool contract as the autosave query.
    unsafe { game_storage_has_checkpoint(entry, 0, RomIdentity { crc, rom_size }, size, exists) }
}
/// # Safety
/// entry is initialized and data has size readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_write_checkpoint(
    entry: *const GameEntry,
    slot: u32,
    RomIdentity { crc, rom_size }: RomIdentity,
    data: *const u8,
    size: usize,
) -> c_int {
    // SAFETY: the initialized catalog record is borrowed only while deriving its state path.
    let Some(path) = unsafe { entry.as_ref() }.and_then(state_path) else {
        return INVALID_STATE;
    };
    // SAFETY: the slot codec derives its own path and borrows size initialized bytes from data.
    state_error(unsafe { state_file_slot_write(path.as_ptr(), slot, crc, rom_size, data, size) })
}
/// # Safety
/// entry is initialized and data has size writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_read_checkpoint(
    entry: *const GameEntry,
    slot: u32,
    RomIdentity { crc, rom_size }: RomIdentity,
    data: *mut u8,
    size: usize,
) -> c_int {
    // SAFETY: the initialized catalog record is borrowed only while deriving its state path.
    let Some(path) = unsafe { entry.as_ref() }.and_then(state_path) else {
        return INVALID_STATE;
    };
    // SAFETY: the terminated auto path is local and the slot decoder enforces the exact output size.
    state_error(unsafe { state_file_slot_read(path.as_ptr(), slot, crc, rom_size, data, size) })
}
/// # Safety
/// entry is initialized and exists is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_has_checkpoint(
    entry: *const GameEntry,
    slot: u32,
    RomIdentity { crc, rom_size }: RomIdentity,
    size: usize,
    exists: *mut bool,
) -> c_int {
    if exists.is_null() {
        return INVALID_ARG;
    }
    // SAFETY: the caller supplies a writable bool, checked above before even the error path.
    unsafe {
        exists.write(false);
    }
    // SAFETY: the initialized catalog record is borrowed only while deriving its state path.
    let Some(path) = unsafe { entry.as_ref() }.and_then(state_path) else {
        return INVALID_STATE;
    };
    // SAFETY: the codec uses its own payload allocation and writes only the caller’s bool.
    state_error(unsafe { state_file_slot_exists(path.as_ptr(), slot, crc, rom_size, size, exists) })
}
