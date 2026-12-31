use super::{
    GameEntry, INVALID_ARG, INVALID_STATE, OK, TAG, c_int, c_void, esp_log_write, state_error,
    state_file_crc32, state_file_read, state_file_slot_exists, state_file_slot_read,
    state_file_slot_write, state_file_write, state_path,
};

/// # Safety
/// data has size readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_crc32(data: *const c_void, size: usize) -> u32 {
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
    let Some(path) = state_path(entry) else {
        return INVALID_STATE;
    };
    let status = unsafe { state_file_write(path.as_ptr(), crc, rom_size, data, size) };
    if status == OK {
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
    let Some(path) = state_path(entry) else {
        return INVALID_STATE;
    };
    let status = unsafe { state_file_read(path.as_ptr(), crc, rom_size, data, size) };
    if status == OK {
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
    unsafe { game_storage_has_slot(entry, 0, crc, rom_size, size, exists) }
}
/// # Safety
/// entry is initialized and data has size readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_save_slot(
    entry: *const GameEntry,
    slot: u32,
    crc: u32,
    rom_size: u32,
    data: *const u8,
    size: usize,
) -> c_int {
    let Some(path) = state_path(entry) else {
        return INVALID_STATE;
    };
    state_error(unsafe { state_file_slot_write(path.as_ptr(), slot, crc, rom_size, data, size) })
}
/// # Safety
/// entry is initialized and data has size writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_load_slot(
    entry: *const GameEntry,
    slot: u32,
    crc: u32,
    rom_size: u32,
    data: *mut u8,
    size: usize,
) -> c_int {
    let Some(path) = state_path(entry) else {
        return INVALID_STATE;
    };
    state_error(unsafe { state_file_slot_read(path.as_ptr(), slot, crc, rom_size, data, size) })
}
/// # Safety
/// entry is initialized and exists is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_has_slot(
    entry: *const GameEntry,
    slot: u32,
    crc: u32,
    rom_size: u32,
    size: usize,
    exists: *mut bool,
) -> c_int {
    if exists.is_null() {
        return INVALID_ARG;
    }
    unsafe {
        exists.write(false);
    }
    let Some(path) = state_path(entry) else {
        return INVALID_STATE;
    };
    state_error(unsafe { state_file_slot_exists(path.as_ptr(), slot, crc, rom_size, size, exists) })
}
