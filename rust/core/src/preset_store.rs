//! Persist and enumerate the supported display presets on the SD card.
use crate::{
    display_preset::{Preset, display_preset_is_default_name, display_preset_valid},
    journal::errno,
    preset_json::{preset_json_decode, preset_json_encode, preset_json_status_name},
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
    fn mkdir(path: *const c_char, mode: u32) -> c_int;
    fn access(path: *const c_char, mode: c_int) -> c_int;
    #[cfg(target_arch = "xtensa")]
    fn esp_log_write(level: c_int, tag: *const c_char, format: *const c_char, ...);
    #[cfg(not(target_arch = "xtensa"))]
    fn host_log(level: c_char, tag: *const c_char, format: *const c_char, ...);
}
struct Buffer(*mut u8);
impl Buffer {
    fn new(size: usize) -> Option<Self> {
        let data = unsafe { malloc(size) }.cast::<u8>();
        if data.is_null() {
            None
        } else {
            Some(Self(data))
        }
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            free(self.0.cast());
        }
    }
}
struct Dir(*mut c_void);
impl Drop for Dir {
    fn drop(&mut self) {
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
    path.append(unsafe { CStr::from_ptr(game_storage_root()) }.to_bytes())?;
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
fn log_invalid(path: *const c_char, status: u32) {
    let name = preset_json_status_name(status);
    #[cfg(target_arch = "xtensa")]
    unsafe {
        esp_log_write(
            2,
            c"presets".as_ptr(),
            c"ignoring %s: %s\n".as_ptr(),
            path,
            name,
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    unsafe {
        host_log(
            b'W' as c_char,
            c"presets".as_ptr(),
            c"ignoring %s: %s".as_ptr(),
            path,
            name,
        );
    }
}
fn log_reserved(path: *const c_char) {
    #[cfg(target_arch = "xtensa")]
    unsafe {
        esp_log_write(
            3,
            c"presets".as_ptr(),
            c"skipping %s: the name Default is reserved\n".as_ptr(),
            path,
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    unsafe {
        host_log(
            b'I' as c_char,
            c"presets".as_ptr(),
            c"skipping %s: the name Default is reserved".as_ptr(),
            path,
        );
    }
}
fn read_preset(path: &Path<192>, mode: u32, scratch: &Buffer, preset: *mut Preset) -> u32 {
    let file = unsafe { fopen(path.ptr(), c"rb".as_ptr()) };
    if file.is_null() {
        return if errno() == 2 { NOT_FOUND } else { IO };
    }
    let length = unsafe { fread(scratch.0.cast(), 1, FILE_MAX + 1, file) };
    let failed = unsafe { ferror(file) } != 0;
    unsafe {
        fclose(file);
    }
    if failed {
        return IO;
    }
    unsafe {
        scratch.0.add(length.min(FILE_MAX)).write(0);
    }
    let status = unsafe { preset_json_decode(scratch.0.cast(), length, mode, preset) };
    if status == 0 {
        OK
    } else {
        log_invalid(path.ptr(), status);
        INVALID
    }
}
// POSIX dirent ABI offsets: the ESP-IDF newlib header uses ino_t(2) and
// d_type(1); the Linux host has ino_t, off_t, reclen and d_type.
#[cfg(target_arch = "xtensa")]
const NAME_OFFSET: usize = 3;
#[cfg(all(not(target_arch = "xtensa"), target_os = "linux"))]
const NAME_OFFSET: usize = 19;
#[cfg(target_os = "macos")]
const NAME_OFFSET: usize = 21;
fn scan(mode: u32, mut visit: impl FnMut(&[u8], &Preset)) -> u32 {
    let Some(directory) = mode_directory(mode) else {
        return IO;
    };
    if unsafe { game_storage_mount() } != 0 {
        return NO_CARD;
    }
    let dir = unsafe { opendir(directory.ptr()) };
    if dir.is_null() {
        return if errno() == 2 { OK } else { IO };
    }
    let dir = Dir(dir);
    let Some(scratch) = Buffer::new(FILE_MAX + 1) else {
        return IO;
    };
    loop {
        let entry = unsafe { readdir(dir.0) };
        if entry.is_null() {
            break;
        }
        let file = unsafe { CStr::from_ptr(entry.cast::<c_char>().add(NAME_OFFSET)) }.to_bytes();
        if !file_valid(file) {
            continue;
        }
        let Some(path) = file_path(mode, file) else {
            continue;
        };
        let mut preset = MaybeUninit::<Preset>::uninit();
        if read_preset(&path, mode, &scratch, preset.as_mut_ptr()) != OK {
            continue;
        }
        let preset = unsafe { preset.assume_init() };
        if unsafe { display_preset_is_default_name(preset.name.as_ptr()) } {
            log_reserved(path.ptr());
            continue;
        }
        visit(file, &preset);
    }
    OK
}
fn copy_name<const N: usize>(bytes: &[u8]) -> [c_char; N] {
    let mut output = [0; N];
    for (dst, &b) in output[..N - 1].iter_mut().zip(bytes) {
        *dst = b as c_char;
    }
    output
}
fn entry_before(a: &Entry, b: &Entry) -> bool {
    let a_name = unsafe { CStr::from_ptr(a.name.as_ptr()) }.to_bytes();
    let b_name = unsafe { CStr::from_ptr(b.name.as_ptr()) }.to_bytes();
    let ordering = a_name
        .iter()
        .map(u8::to_ascii_lowercase)
        .cmp(b_name.iter().map(u8::to_ascii_lowercase));
    if ordering.is_eq() {
        unsafe {
            CStr::from_ptr(a.file.as_ptr()).to_bytes() < CStr::from_ptr(b.file.as_ptr()).to_bytes()
        }
    } else {
        ordering.is_lt()
    }
}
/// # Safety
/// Entries are writable for 16 objects and count writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn preset_store_list(mode: u32, entries: *mut Entry, count: *mut u32) -> u32 {
    if entries.is_null() || count.is_null() {
        return INVALID;
    }
    let mut total = 0usize;
    let status = scan(mode, |file, preset| {
        let candidate = Entry {
            file: copy_name(file),
            name: preset.name,
        };
        let mut at = total;
        while at > 0 && entry_before(&candidate, unsafe { &*entries.add(at - 1) }) {
            at -= 1;
        }
        if at >= MAX {
            return;
        }
        let last = total.min(MAX - 1);
        unsafe {
            ptr::copy(entries.add(at), entries.add(at + 1), last - at);
            entries.add(at).write(candidate);
        }
        total = (total + 1).min(MAX);
    });
    unsafe {
        count.write(if status == OK { total as u32 } else { 0 });
    }
    status
}
/// # Safety
/// File is a C string and preset writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn preset_store_load(
    mode: u32,
    file: *const c_char,
    preset: *mut Preset,
) -> u32 {
    if file.is_null() || preset.is_null() {
        return INVALID;
    }
    let file = unsafe { CStr::from_ptr(file) }.to_bytes();
    if file.contains(&b'/') || !file_valid(file) {
        return INVALID;
    }
    let Some(path) = file_path(mode, file) else {
        return INVALID;
    };
    if unsafe { game_storage_mount() } != 0 {
        return NO_CARD;
    }
    let Some(scratch) = Buffer::new(FILE_MAX + 1) else {
        return IO;
    };
    read_preset(&path, mode, &scratch, preset)
}
fn make_directory(path: *const c_char) -> bool {
    (unsafe { mkdir(path, 0o777) == 0 }) || errno() == 17
}
fn directories(mode: u32) -> bool {
    for parent in [b"/inkboy".as_slice(), b"/inkboy/presets"] {
        let mut path = Path::<192>::new();
        if path
            .append(unsafe { CStr::from_ptr(game_storage_root()) }.to_bytes())
            .is_none()
            || path.append(parent).is_none()
            || !make_directory(path.ptr())
        {
            return false;
        }
    }
    mode_directory(mode).is_some_and(|path| make_directory(path.ptr()))
}
fn write_preset(path: &Path<192>, preset: &Preset) -> u32 {
    let Some(json) = Buffer::new(2048) else {
        return IO;
    };
    let mut length = 0;
    if unsafe {
        preset_json_encode(preset, json.0, 2048, &mut length)
            && save_file_replace(path.ptr(), json.0, length)
    } {
        OK
    } else {
        IO
    }
}
/// # Safety
/// Source must be initialized and saved writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn preset_store_save_new(source: *const Preset, saved: *mut Preset) -> u32 {
    let Some(source) = (unsafe { source.as_ref() }) else {
        return INVALID;
    };
    if saved.is_null() || !unsafe { display_preset_valid(source) } {
        return INVALID;
    }
    let mut count = 0;
    let status = scan(source.mode, |_, _| count += 1);
    if status != OK {
        return status;
    }
    if count >= MAX {
        return FULL;
    }
    if !directories(source.mode) {
        return IO;
    }
    for number in 1..=999 {
        let mut file = Path::<32>::new();
        if write!(file, "user-{number}.json").is_err() {
            return IO;
        }
        let Some(path) = file_path(source.mode, &file.bytes[..file.used]) else {
            return IO;
        };
        if unsafe { access(path.ptr(), 0) } == 0 {
            continue;
        }
        let mut name = Path::<21>::new();
        if write!(name, "User {number}").is_err() {
            return IO;
        }
        let mut named = *source;
        named.name = copy_name(&name.bytes[..name.used]);
        let status = write_preset(&path, &named);
        if status == OK {
            unsafe {
                saved.write(named);
            }
        }
        return status;
    }
    FULL
}
/// # Safety
/// Preset must be initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn preset_store_overwrite(preset: *const Preset) -> u32 {
    let Some(preset) = (unsafe { preset.as_ref() }) else {
        return INVALID;
    };
    if !unsafe { display_preset_valid(preset) }
        || unsafe { display_preset_is_default_name(preset.name.as_ptr()) }
    {
        return INVALID;
    }
    let name = unsafe { CStr::from_ptr(preset.name.as_ptr()) };
    let mut found = [0; 32];
    let status = scan(preset.mode, |file, p| {
        if unsafe { CStr::from_ptr(p.name.as_ptr()) } == name
            && (found[0] == 0 || file < unsafe { CStr::from_ptr(found.as_ptr()) }.to_bytes())
        {
            found = copy_name(file);
        }
    });
    if status != OK {
        return status;
    }
    if found[0] == 0 {
        return NOT_FOUND;
    }
    let Some(path) = file_path(
        preset.mode,
        unsafe { CStr::from_ptr(found.as_ptr()) }.to_bytes(),
    ) else {
        return IO;
    };
    write_preset(&path, preset)
}
