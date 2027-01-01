//! Persist and enumerate the supported display presets on the SD card.
use crate::{
    display_preset::{Preset, display_preset_is_default_name, display_preset_valid},
    journal::errno,
    preset_json::{preset_json_decode, preset_json_encode, preset_json_status_name},
    target_abi::posix::{DIRENT_NAME_OFFSET, EEXIST, ENOENT, F_OK, Mode},
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    fmt::{self, Write},
    mem::MaybeUninit,
    ptr,
};
const OK: u32 = 0;
const NO_CARD: u32 = 1;
const IO: u32 = 2;
const INVALID: u32 = 3;
const NOT_FOUND: u32 = 4;
const FULL: u32 = 5;
const MAX: usize = 16;
const FILE_MAX: usize = 8192;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Entry {
    pub file: [c_char; 32],
    pub name: [c_char; 21],
}
crate::target_abi::layout!(Entry, PRESET_ENTRY_T_SIZE, PRESET_ENTRY_T_ALIGN,
    file => PRESET_ENTRY_T_file,
    name => PRESET_ENTRY_T_name,
);
unsafe extern "C" {
    fn game_storage_root() -> *const c_char;
    fn game_storage_mount() -> c_int;
    fn save_file_replace(path: *const c_char, data: *const u8, length: usize) -> bool;
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fread(data: *mut c_void, size: usize, count: usize, file: *mut c_void) -> usize;
    fn ferror(file: *mut c_void) -> c_int;
    fn fclose(file: *mut c_void) -> c_int;
    fn malloc(size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
    fn opendir(path: *const c_char) -> *mut c_void;
    fn readdir(dir: *mut c_void) -> *mut c_void;
    fn closedir(dir: *mut c_void) -> c_int;
    fn mkdir(path: *const c_char, mode: Mode) -> c_int;
    fn access(path: *const c_char, mode: c_int) -> c_int;
    #[cfg(target_arch = "xtensa")]
    fn esp_log_write(level: c_int, tag: *const c_char, format: *const c_char, ...);
    #[cfg(not(target_arch = "xtensa"))]
    fn host_log(level: c_char, tag: *const c_char, format: *const c_char, ...);
}
fn storage_root() -> &'static [u8] {
    // SAFETY: The storage backend returns the static terminated SD root.
    unsafe { CStr::from_ptr(game_storage_root()) }.to_bytes()
}

fn mounted() -> bool {
    // SAFETY: Preset I/O runs on the application task, which owns the card outside USB mode.
    unsafe { game_storage_mount() == 0 }
}

fn field(value: &[c_char]) -> &[u8] {
    // SAFETY: c_char has byte layout and every bit pattern is valid for u8. The borrow is unchanged.
    let bytes = unsafe { core::slice::from_raw_parts(value.as_ptr().cast::<u8>(), value.len()) };
    bytes.split(|&b| b == 0).next().unwrap_or_default()
}

fn reserved(preset: &Preset) -> bool {
    let name = &preset.name;
    // SAFETY: The explicit terminator check bounds the C string to this borrowed name field.
    name.contains(&0) && unsafe { display_preset_is_default_name(name.as_ptr()) }
}

struct Buffer<const N: usize>(*mut u8);
impl<const N: usize> Buffer<N> {
    fn new() -> Option<Self> {
        // SAFETY: Scratch storage is byte-aligned, and callers only receive successful allocations.
        let data = unsafe { malloc(N) }.cast::<u8>();
        if data.is_null() {
            None
        } else {
            Some(Self(data))
        }
    }
}
impl<const N: usize> Drop for Buffer<N> {
    fn drop(&mut self) {
        // SAFETY: The sole owner releases its non-null malloc result after all preset I/O.
        unsafe {
            free(self.0.cast());
        }
    }
}
struct Dir(*mut c_void);
impl Drop for Dir {
    fn drop(&mut self) {
        // SAFETY: Dir takes ownership only after opendir succeeds and closes the stream once.
        unsafe {
            closedir(self.0);
        }
    }
}
struct Path<const N: usize> {
    bytes: [u8; N],
    used: usize,
}
impl<const N: usize> Path<N> {
    fn new() -> Self {
        Self {
            bytes: [0; N],
            used: 0,
        }
    }
    fn append(&mut self, bytes: &[u8]) -> Option<()> {
        if bytes.len() >= N - self.used {
            return None;
        }
        self.bytes[self.used..self.used + bytes.len()].copy_from_slice(bytes);
        self.used += bytes.len();
        self.bytes[self.used] = 0;
        Some(())
    }
    fn ptr(&self) -> *const c_char {
        self.bytes.as_ptr().cast()
    }
}
impl<const N: usize> Write for Path<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.append(s.as_bytes()).ok_or(fmt::Error)
    }
}
fn mode_directory(mode: u32) -> Option<Path<192>> {
    let name = match mode {
        0 => b"dithered".as_slice(),
        1 => b"grayscale",
        _ => return None,
    };
    let mut path = Path::new();
    path.append(storage_root())?;
    path.append(b"/inkboy/presets/")?;
    path.append(name)?;
    Some(path)
}
fn file_path(mode: u32, file: &[u8]) -> Option<Path<192>> {
    let mut path = mode_directory(mode)?;
    path.append(b"/")?;
    path.append(file)?;
    Some(path)
}
fn file_valid(file: &[u8]) -> bool {
    file.len() > 5
        && file.len() <= 31
        && file[0] != b'.'
        && file[file.len() - 5..].eq_ignore_ascii_case(b".json")
}
fn copy_name<const N: usize>(bytes: &[u8]) -> [c_char; N] {
    let mut output = [0; N];
    for (dst, &b) in output[..N - 1].iter_mut().zip(bytes) {
        *dst = b as c_char;
    }
    output
}

mod log;
mod read;
mod write;
use read::scan;
pub use read::{preset_store_list, preset_store_load};
pub use write::{preset_store_overwrite, preset_store_save_new};
