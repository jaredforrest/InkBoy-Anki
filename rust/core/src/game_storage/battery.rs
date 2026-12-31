use super::{
    FAIL, GameEntry, INVALID_STATE, NOT_FOUND, OK, PATH, TAG, append, c_char, c_int, esp_log_write,
    gb_emulator_rom_save_accepted, paths, rom_file_read_upto, save_file_replace,
};

unsafe fn read_save(
    path: *const c_char,
    rom: *const u8,
    rom_size: usize,
    data: *mut u8,
    capacity: usize,
    loaded: *mut usize,
) -> c_int {
    let status = unsafe { rom_file_read_upto(path, data, capacity, loaded) };
    if status == OK && !unsafe { gb_emulator_rom_save_accepted(rom, rom_size, *loaded) } {
        2
    } else {
        status
    }
}
/// # Safety
/// entry is initialized; rom has rom_size readable bytes; data has capacity writable bytes; loaded is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_load_save(
    entry: *const GameEntry,
    rom: *const u8,
    rom_size: usize,
    data: *mut u8,
    capacity: usize,
    loaded: *mut usize,
) -> c_int {
    if capacity == 0 || loaded.is_null() {
        return INVALID_STATE;
    }
    let Some((_, save)) = paths(entry) else {
        return INVALID_STATE;
    };
    let status = unsafe { read_save(save.as_ptr(), rom, rom_size, data, capacity, loaded) };
    if status != OK {
        let Some(backup) = append::<{ PATH + 4 }>(&save, b".bak") else {
            return FAIL;
        };
        let backup = unsafe { read_save(backup.as_ptr(), rom, rom_size, data, capacity, loaded) };
        if backup == OK {
            unsafe {
                esp_log_write(2, TAG.as_ptr(), c"Recovered backup save".as_ptr());
            }
            return OK;
        }
        return if status == 1 && backup == 1 {
            NOT_FOUND
        } else {
            FAIL
        };
    }
    unsafe {
        esp_log_write(3, TAG.as_ptr(), c"SAVE_LOADED,bytes,%zu".as_ptr(), *loaded);
    }
    OK
}
/// # Safety
/// entry is initialized and data has size readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_save(
    entry: *const GameEntry,
    data: *const u8,
    size: usize,
) -> c_int {
    if size == 0 {
        return INVALID_STATE;
    }
    let Some((_, save)) = paths(entry) else {
        return INVALID_STATE;
    };
    if !unsafe { save_file_replace(save.as_ptr(), data, size) } {
        return FAIL;
    }
    unsafe {
        esp_log_write(3, TAG.as_ptr(), c"SAVE_WRITTEN,bytes,%zu".as_ptr(), size);
    }
    OK
}
