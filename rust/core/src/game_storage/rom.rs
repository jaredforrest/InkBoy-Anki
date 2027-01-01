use super::{
    FAIL, GameEntry, INVALID_SIZE, INVALID_STATE, NO_MEM, NOT_SUPPORTED, OK, PathBuffer, TAG,
    c_int, esp_err_to_name, esp_log_write, gb_emulator_validate_rom, heap_caps_free,
    heap_caps_malloc, inkboy_storage_file_info, paths, ptr, rom_file_read,
};

unsafe fn validate_file(path: &PathBuffer, memory: *mut u8, bytes: usize) -> c_int {
    if memory.is_null() {
        NO_MEM
    // SAFETY: the allocator reserved the full byte count and the catalog NUL-terminated path.
    } else if unsafe { rom_file_read(path.as_ptr(), memory, bytes) } != 0 {
        FAIL
    // SAFETY: the exact-length read succeeded, so every byte inspected by the validator is initialized.
    } else if !unsafe { gb_emulator_validate_rom(memory, bytes) } {
        NOT_SUPPORTED
    } else {
        OK
    }
}

/// # Safety
/// entry is initialized; rom and size are writable. On success the caller owns the returned allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_read(
    entry: *const GameEntry,
    rom: *mut *mut u8,
    size: *mut usize,
) -> c_int {
    // SAFETY: the caller lends separate pointer and length outputs, initialized before any failure.
    unsafe {
        rom.write(ptr::null_mut());
        size.write(0);
    }
    // SAFETY: a non-null entry is an initialized catalog record for the duration of path derivation.
    let Some((path, _)) = unsafe { entry.as_ref() }.and_then(paths) else {
        return INVALID_STATE;
    };
    let mut bytes = 0;
    // SAFETY: path is terminated and bytes is an independent writable size_t.
    let result = unsafe { inkboy_storage_file_info(path.as_ptr(), &mut bytes) };
    let mut memory = ptr::null_mut::<u8>();
    let error = if result != OK {
        result
    } else if !(32768..=2 * 1024 * 1024).contains(&bytes) {
        INVALID_SIZE
    } else {
        // SAFETY: the bounded byte count and SPIRAM | 8BIT caps request byte-addressable storage.
        memory = unsafe { heap_caps_malloc(bytes, (1 << 10) | (1 << 2)) }.cast();
        // SAFETY: the pointer is either null or the full bytes allocation. validate_file handles null first.
        unsafe { validate_file(&path, memory, bytes) }
    };
    if error != OK {
        // SAFETY: esp_err_to_name returns a C string. The untransferred heap base is null or owned here.
        unsafe {
            esp_log_write(
                2,
                TAG.as_ptr(),
                c"GAME_ROM_LOAD_FAILED,error,%s".as_ptr(),
                esp_err_to_name(error),
            );
            heap_caps_free(memory.cast());
        }
        return error;
    }
    // SAFETY: the validated ROM has at least 32768 bytes including both header offsets.
    // The static format takes the path, size_t and two unsigned ints. Transfer ownership once.
    unsafe {
        esp_log_write(
            3,
            TAG.as_ptr(),
            c"GAME_ROM_LOADED,path,%s,bytes,%zu,mapper,%02x,ram_code,%u".as_ptr(),
            path.as_ptr(),
            bytes,
            u32::from(*memory.add(0x147)),
            u32::from(*memory.add(0x149)),
        );
        rom.write(memory);
        size.write(bytes);
    }
    OK
}
