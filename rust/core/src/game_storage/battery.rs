use super::{
    FAIL, GameEntry, INVALID_STATE, NOT_FOUND, OK, PATH, TAG, append, c_char, c_int, esp_log_write,
    gb_emulator_rom_save_accepted, paths, rom_file_read_upto, save_file_replace,
};

struct SaveBuffer {
    data: *mut u8,
    capacity: usize,
    loaded: *mut usize,
}
unsafe fn read_save(
    path: *const c_char,
    rom: *const u8,
    rom_size: usize,
    output: &SaveBuffer,
) -> c_int {
    let SaveBuffer {
        data,
        capacity,
        loaded,
    } = *output;
    // SAFETY: the terminated primary or backup path and disjoint outputs live through the bounded read.
    let status = unsafe { rom_file_read_upto(path, data, capacity, loaded) };
    // SAFETY: OK initializes loaded. The emulator checks ROM length before reading its header.
    if status == OK && !unsafe { gb_emulator_rom_save_accepted(rom, rom_size, *loaded) } {
        2
    } else {
        status
    }
}
/// # Safety
/// entry is initialized and rom has rom_size readable bytes.
/// data and loaded are separate writable outputs of capacity bytes and one usize respectively.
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
    // SAFETY: a non-null entry is an initialized record borrowed for path construction only.
    let Some((_, save)) = unsafe { entry.as_ref() }.and_then(paths) else {
        return INVALID_STATE;
    };
    let output = SaveBuffer {
        data,
        capacity,
        loaded,
    };
    // SAFETY: catalog paths are terminated. The ROM and the two independent output buffers remain live.
    let status = unsafe { read_save(save.as_ptr(), rom, rom_size, &output) };
    if status != OK {
        let Some(backup) = append::<{ PATH + 4 }>(&save, b".bak") else {
            return FAIL;
        };
        // SAFETY: append reserves a terminator and the first attempt retained no output pointers.
        let backup = unsafe { read_save(backup.as_ptr(), rom, rom_size, &output) };
        if backup == OK {
            // SAFETY: the tag and message are static with no format arguments.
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
    // SAFETY: a successful read initialized loaded as usize, matching the static %zu format.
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
    // SAFETY: a non-null entry is an initialized record borrowed for path construction only.
    let Some((_, save)) = unsafe { entry.as_ref() }.and_then(paths) else {
        return INVALID_STATE;
    };
    // SAFETY: the catalog terminated save and replace reads exactly size bytes before returning.
    if !unsafe { save_file_replace(save.as_ptr(), data, size) } {
        return FAIL;
    }
    // SAFETY: the static format has one size_t argument supplied by size.
    unsafe {
        esp_log_write(3, TAG.as_ptr(), c"SAVE_WRITTEN,bytes,%zu".as_ptr(), size);
    }
    OK
}
