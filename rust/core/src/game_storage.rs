//! Game catalog, ROM validation and durable battery/state-file operations.
//! The SD mount and emulator storage codecs remain behind their existing hardware APIs.
use crate::game_selection::GameEntry;
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
};
const OK: c_int = 0;
const FAIL: c_int = -1;
const NO_MEM: c_int = 0x101;
const INVALID_ARG: c_int = 0x102;
const INVALID_STATE: c_int = 0x103;
const INVALID_SIZE: c_int = 0x104;
const NOT_FOUND: c_int = 0x105;
const NOT_SUPPORTED: c_int = 0x106;
const INVALID_CRC: c_int = 0x109;
const PATH: usize = 288;
const ROM_DIR: &CStr = c"/sdcard/roms";
const TAG: &CStr = c"storage";

unsafe extern "C" {
    fn inkboy_storage_mounted() -> bool;
    fn inkboy_storage_file_info(path: *const c_char, size: *mut usize) -> c_int;
    fn game_storage_mount() -> c_int;
    fn game_catalog_scan(
        directory: *const c_char,
        entries: *mut GameEntry,
        capacity: usize,
        count: *mut usize,
        truncated: *mut bool,
    ) -> bool;
    fn game_catalog_paths(
        directory: *const c_char,
        entry: *const GameEntry,
        rom: *mut c_char,
        save: *mut c_char,
    ) -> bool;
    fn heap_caps_malloc(size: usize, caps: u32) -> *mut c_void;
    fn heap_caps_free(data: *mut c_void);
    fn rom_file_read(path: *const c_char, buffer: *mut u8, capacity: usize) -> c_int;
    fn rom_file_read_upto(
        path: *const c_char,
        buffer: *mut u8,
        capacity: usize,
        length: *mut usize,
    ) -> c_int;
    fn gb_emulator_validate_rom(rom: *const u8, size: usize) -> bool;
    fn gb_emulator_rom_save_accepted(rom: *const u8, rom_size: usize, save_size: usize) -> bool;
    fn save_file_replace(path: *const c_char, data: *const u8, size: usize) -> bool;
    fn state_file_crc32(data: *const c_void, size: usize) -> u32;
    fn state_file_write(
        path: *const c_char,
        crc: u32,
        rom_size: u32,
        data: *const u8,
        size: usize,
    ) -> c_int;
    fn state_file_read(
        path: *const c_char,
        crc: u32,
        rom_size: u32,
        data: *mut u8,
        size: usize,
    ) -> c_int;
    fn state_file_slot_write(
        path: *const c_char,
        slot: u32,
        crc: u32,
        rom_size: u32,
        data: *const u8,
        size: usize,
    ) -> c_int;
    fn state_file_slot_read(
        path: *const c_char,
        slot: u32,
        crc: u32,
        rom_size: u32,
        data: *mut u8,
        size: usize,
    ) -> c_int;
    fn state_file_slot_exists(
        path: *const c_char,
        slot: u32,
        crc: u32,
        rom_size: u32,
        size: usize,
        exists: *mut bool,
    ) -> c_int;
    fn esp_log_write(level: c_int, tag: *const c_char, format: *const c_char, ...);
    fn esp_err_to_name(error: c_int) -> *const c_char;
}
type PathBuffer = [c_char; PATH];
fn state_error(status: c_int) -> c_int {
    match status {
        0 => OK,
        1 => NOT_FOUND,
        3 => INVALID_CRC,
        4 => NOT_SUPPORTED,
        5 => INVALID_SIZE,
        _ => FAIL,
    }
}
fn paths(entry: *const GameEntry) -> Option<(PathBuffer, PathBuffer)> {
    let mut rom = [0; PATH];
    let mut save = [0; PATH];
    if unsafe {
        inkboy_storage_mounted()
            && game_catalog_paths(ROM_DIR.as_ptr(), entry, rom.as_mut_ptr(), save.as_mut_ptr())
    } {
        Some((rom, save))
    } else {
        None
    }
}
fn append<const N: usize>(source: &[c_char], suffix: &[u8]) -> Option<[c_char; N]> {
    let length = source.iter().position(|&b| b == 0)?;
    if length + suffix.len() >= N {
        return None;
    }
    let mut output = [0; N];
    output[..length].copy_from_slice(&source[..length]);
    for (dst, &byte) in output[length..].iter_mut().zip(suffix) {
        *dst = byte as c_char;
    }
    Some(output)
}
fn state_path(entry: *const GameEntry) -> Option<PathBuffer> {
    append(&paths(entry)?.0, b".state")
}
/// # Safety
/// entry points to a valid GameEntry and path has PATH writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_video_path(entry: *const c_void, path: *mut c_char) -> bool {
    let Some(pathname) = paths(entry.cast()).and_then(|(rom, _)| append::<PATH>(&rom, b".video"))
    else {
        return false;
    };
    unsafe {
        ptr::copy_nonoverlapping(pathname.as_ptr(), path, PATH);
    }
    true
}
/// # Safety
/// entries has capacity writable GameEntry slots; count and truncated are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_list(
    entries: *mut GameEntry,
    capacity: usize,
    count: *mut usize,
    truncated: *mut bool,
) -> c_int {
    let error = unsafe { game_storage_mount() };
    if error != OK {
        return error;
    }
    if unsafe { game_catalog_scan(ROM_DIR.as_ptr(), entries, capacity, count, truncated) } {
        OK
    } else {
        FAIL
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
    unsafe {
        rom.write(ptr::null_mut());
        size.write(0);
    }
    let Some((path, _)) = paths(entry) else {
        return INVALID_STATE;
    };
    let mut bytes = 0;
    let result = unsafe { inkboy_storage_file_info(path.as_ptr(), &mut bytes) };
    let mut memory = ptr::null_mut::<u8>();
    let error = if result != OK {
        result
    } else if !(32768..=2 * 1024 * 1024).contains(&bytes) {
        INVALID_SIZE
    } else {
        memory = unsafe { heap_caps_malloc(bytes, (1 << 10) | (1 << 2)) }.cast();
        if memory.is_null() {
            NO_MEM
        } else if unsafe { rom_file_read(path.as_ptr(), memory, bytes) } != 0 {
            FAIL
        } else if !unsafe { gb_emulator_validate_rom(memory, bytes) } {
            NOT_SUPPORTED
        } else {
            OK
        }
    };
    if error != OK {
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
