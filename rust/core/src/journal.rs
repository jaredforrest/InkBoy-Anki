//! Durable, versioned review journal, compatible with existing SD cards.
use core::{
    ffi::{c_char, c_int, c_long, c_void},
    ptr, slice,
};

const MAX_RECORD: usize = 16384;
const HEADER_SIZE: usize = 12;
const MAGIC: [u8; 4] = *b"IBR\x01";
const ENOENT: c_int = 2;
const O_WRONLY: c_int = 1;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ok = 0,
    Io,
    Corrupt,
    TornTail,
    Stopped,
}

pub type Visitor = unsafe extern "C" fn(*mut c_void, *const c_void, usize) -> bool;

unsafe extern "C" {
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fclose(file: *mut c_void) -> c_int;
    fn fread(buffer: *mut c_void, size: usize, count: usize, file: *mut c_void) -> usize;
    fn fwrite(buffer: *const c_void, size: usize, count: usize, file: *mut c_void) -> usize;
    fn ferror(file: *mut c_void) -> c_int;
    fn fflush(file: *mut c_void) -> c_int;
    fn fileno(file: *mut c_void) -> c_int;
    fn fsync(fd: c_int) -> c_int;
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn ftruncate(fd: c_int, length: c_long) -> c_int;
    fn malloc(size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
}

pub(crate) fn errno() -> c_int {
    #[cfg(target_arch = "xtensa")]
    unsafe extern "C" {
        fn __errno() -> *const c_int;
    }
    #[cfg(target_os = "linux")]
    unsafe extern "C" {
        fn __errno_location() -> *const c_int;
    }
    #[cfg(target_os = "macos")]
    unsafe extern "C" {
        fn __error() -> *const c_int;
    }
    #[cfg(target_arch = "xtensa")]
    unsafe {
        *__errno()
    }
    #[cfg(target_os = "linux")]
    unsafe {
        *__errno_location()
    }
    #[cfg(target_os = "macos")]
    unsafe {
        *__error()
    }
}

struct File(*mut c_void);

impl File {
    fn read(&self, bytes: &mut [u8]) -> Result<usize, State> {
        let n = unsafe { fread(bytes.as_mut_ptr().cast(), 1, bytes.len(), self.0) };
        if unsafe { ferror(self.0) } != 0 {
            Err(State::Io)
        } else {
            Ok(n)
        }
    }
    fn write(&self, bytes: &[u8]) -> bool {
        unsafe { fwrite(bytes.as_ptr().cast(), 1, bytes.len(), self.0) == bytes.len() }
    }
    fn sync(&self) -> bool {
        unsafe { fflush(self.0) == 0 && fsync(fileno(self.0)) == 0 }
    }
    fn close(mut self) -> bool {
        let file = core::mem::replace(&mut self.0, ptr::null_mut());
        unsafe { fclose(file) == 0 }
    }
}

impl Drop for File {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { fclose(self.0) };
        }
    }
}

struct Buffer(*mut c_void);

impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe { free(self.0) };
    }
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 != 0 { 0xedb88320 } else { 0 };
        }
    }
    !crc
}

fn scan_file(file: &File, visit: Option<Visitor>, context: *mut c_void, valid: &mut u64) -> State {
    let mut header = [0; HEADER_SIZE];
    loop {
        match file.read(&mut header) {
            Ok(0) => return State::Ok,
            Ok(HEADER_SIZE) => (),
            Ok(_) => return State::TornTail,
            Err(state) => return state,
        }
        let length = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
        let checksum = u32::from_le_bytes(header[8..12].try_into().unwrap());
        if header[..4] != MAGIC || !(1..=MAX_RECORD).contains(&length) {
            return State::Corrupt;
        }
        let buffer = Buffer(unsafe { malloc(length) });
        if buffer.0.is_null() {
            return State::Io;
        }
        unsafe { ptr::write_bytes(buffer.0.cast::<u8>(), 0, length) };
        let data = unsafe { slice::from_raw_parts_mut(buffer.0.cast::<u8>(), length) };
        match file.read(data) {
            Ok(n) if n == length => (),
            Ok(_) => return State::TornTail,
            Err(state) => return state,
        }
        if crc32(data) != checksum {
            return State::Corrupt;
        }
        *valid += (HEADER_SIZE + length) as u64;
        if visit
            .is_some_and(|visitor| !unsafe { visitor(context, data.as_ptr().cast(), data.len()) })
        {
            return State::Stopped;
        }
    }
}

/// # Safety
/// Path must point to a C string, valid_bytes must be writable, and visitor must obey its callback contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_journal_scan(
    path: *const c_char,
    visit: Option<Visitor>,
    context: *mut c_void,
    valid_bytes: *mut u64,
) -> State {
    if path.is_null() || valid_bytes.is_null() {
        return State::Io;
    }
    unsafe { valid_bytes.write(0) };
    let raw = unsafe { fopen(path, c"rb".as_ptr()) };
    if raw.is_null() {
        return if errno() == ENOENT {
            State::Ok
        } else {
            State::Io
        };
    }
    let file = File(raw);
    let state = scan_file(&file, visit, context, unsafe { &mut *valid_bytes });
    if !file.close() && state == State::Ok {
        State::Io
    } else {
        state
    }
}

/// # Safety
/// Non-null path must point to a C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_journal_recover_tail(path: *const c_char) -> State {
    let mut valid = 0;
    let state = unsafe { anki_journal_scan(path, None, ptr::null_mut(), &mut valid) };
    if state != State::TornTail {
        return state;
    }
    let Ok(length) = c_long::try_from(valid) else {
        return State::Io;
    };
    let fd = unsafe { open(path, O_WRONLY) };
    if fd < 0 {
        return State::Io;
    }
    let ok = unsafe { ftruncate(fd, length) == 0 && fsync(fd) == 0 };
    if unsafe { close(fd) } == 0 && ok {
        State::Ok
    } else {
        State::Io
    }
}

/// # Safety
/// Path must be a C string and record must reference length readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_journal_append(
    path: *const c_char,
    record: *const c_void,
    length: usize,
) -> State {
    if path.is_null() || record.is_null() || !(1..=MAX_RECORD).contains(&length) {
        return State::Io;
    }
    let mut valid = 0;
    let state = unsafe { anki_journal_scan(path, None, ptr::null_mut(), &mut valid) };
    if state != State::Ok {
        return state;
    }
    let raw = unsafe { fopen(path, c"ab".as_ptr()) };
    if raw.is_null() {
        return State::Io;
    }
    let file = File(raw);
    let data = unsafe { slice::from_raw_parts(record.cast::<u8>(), length) };
    let mut header = [0; HEADER_SIZE];
    header[..4].copy_from_slice(&MAGIC);
    header[4..8].copy_from_slice(&(length as u32).to_le_bytes());
    header[8..12].copy_from_slice(&crc32(data).to_le_bytes());
    let ok = file.write(&header) && file.write(data) && file.sync();
    if file.close() && ok {
        State::Ok
    } else {
        State::Io
    }
}
