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
fn rom_dir() -> *const c_char {
    #[cfg(not(target_arch = "xtensa"))]
    {
        // SAFETY: the host harness fixes HOST_TEST_DIR before launching the test process.
        let scratch = unsafe { libc::getenv(c"HOST_TEST_DIR".as_ptr()) };
        if !scratch.is_null() {
            return scratch;
        }
    }
    ROM_DIR.as_ptr()
}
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
fn paths(entry: &GameEntry) -> Option<(PathBuffer, PathBuffer)> {
    let mut rom = [0; PATH];
    let mut save = [0; PATH];
    // SAFETY: the catalog bounds name reads to GameEntry and writes two distinct GAME_PATH_BYTES arrays.
    if unsafe {
        inkboy_storage_mounted()
            && game_catalog_paths(rom_dir(), entry, rom.as_mut_ptr(), save.as_mut_ptr())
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
fn state_path(entry: &GameEntry) -> Option<PathBuffer> {
    append(&paths(entry)?.0, b".state")
}
/// # Safety
/// entry points to a valid GameEntry and path has PATH writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_video_path(entry: *const c_void, path: *mut c_char) -> bool {
    // SAFETY: a non-null entry is an initialized catalog record, borrowed only to construct paths.
    let Some(pathname) = unsafe { entry.cast::<GameEntry>().as_ref() }
        .and_then(paths)
        .and_then(|(rom, _)| append::<PATH>(&rom, b".video"))
    else {
        return false;
    };
    // SAFETY: pathname is a fresh PATH-byte array independent of the caller’s output.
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
    // SAFETY: the storage task performs the idempotent mount before starting the directory scan.
    let error = unsafe { game_storage_mount() };
    if error != OK {
        return error;
    }
    // SAFETY: the scanner writes at most capacity records and uses separate count and truncation outputs.
    if unsafe { game_catalog_scan(rom_dir(), entries, capacity, count, truncated) } {
        OK
    } else {
        FAIL
    }
}

mod rom;
pub use rom::game_storage_read;
mod battery;
pub use battery::{game_storage_read_battery, game_storage_save};
mod state;
pub use state::{
    game_storage_crc32, game_storage_has_checkpoint, game_storage_has_state,
    game_storage_load_state, game_storage_read_checkpoint, game_storage_save_state,
    game_storage_write_checkpoint,
};

#[cfg(target_arch = "xtensa")]
mod sd;
