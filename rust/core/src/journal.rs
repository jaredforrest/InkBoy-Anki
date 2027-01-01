//! Durable, versioned review journal, compatible with existing SD cards.
use crate::target_abi::posix::{ENOENT, O_WRONLY, Offset};
use core::{
    ffi::{c_char, c_int, c_void},
    ptr, slice,
};

const MAX_RECORD: usize = 16384;
const HEADER_SIZE: usize = 12;
const MAGIC: [u8; 4] = *b"IBR\x01";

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
    fn ftruncate(fd: c_int, length: Offset) -> c_int;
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
    // SAFETY: Newlib exposes the current task's live errno slot for an immediate value copy.
    unsafe {
        *__errno()
    }
    #[cfg(target_os = "linux")]
    // SAFETY: Linux libc returns the current thread's errno pointer and it does not escape.
    unsafe {
        *__errno_location()
    }
    #[cfg(target_os = "macos")]
    // SAFETY: Darwin libc returns the calling thread's errno address, read before another C call.
    unsafe {
        *__error()
    }
}

struct File(*mut c_void);

impl File {
    fn read(&self, bytes: &mut [u8]) -> Result<usize, State> {
        // SAFETY: The open stream writes at most the exclusive slice length in single-byte elements.
        let n = unsafe { fread(bytes.as_mut_ptr().cast(), 1, bytes.len(), self.0) };
        // SAFETY: The owned stream stays open while checking the preceding read.
        if unsafe { ferror(self.0) } != 0 {
            Err(State::Io)
        } else {
            Ok(n)
        }
    }
    fn write(&self, bytes: &[u8]) -> bool {
        // SAFETY: The immutable byte slice remains live through the synchronous append.
        unsafe { fwrite(bytes.as_ptr().cast(), 1, bytes.len(), self.0) == bytes.len() }
    }
    fn sync(&self) -> bool {
        // SAFETY: The open stream retains its descriptor across flush and sync.
        unsafe { fflush(self.0) == 0 && fsync(fileno(self.0)) == 0 }
    }
    fn close(mut self) -> bool {
        let file = core::mem::replace(&mut self.0, ptr::null_mut());
        // SAFETY: The consumed guard transfers its live stream once and Drop sees a null slot.
        unsafe { fclose(file) == 0 }
    }
}

impl Drop for File {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: A non-null slot means the sole stream owner has yet to close it.
            unsafe { fclose(self.0) };
        }
    }
}

struct Buffer {
    data: *mut u8,
    length: usize,
}

impl Buffer {
    fn new(length: usize) -> Option<Self> {
        if !(1..=MAX_RECORD).contains(&length) {
            return None;
        }
        // SAFETY: The record length is positive and bounded. Null is checked before initialization.
        let data = unsafe { malloc(length) }.cast::<u8>();
        if data.is_null() {
            return None;
        }
        // SAFETY: This fresh allocation provides exactly length writable bytes.
        unsafe { ptr::write_bytes(data, 0, length) };
        Some(Self { data, length })
    }

    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: The constructor initialized the full allocation and the exclusive borrow keeps it live.
        unsafe { slice::from_raw_parts_mut(self.data, self.length) }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: This guard owns the malloc result and all record borrows have ended.
        unsafe { free(self.data.cast()) };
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

unsafe fn scan_file(file: &File, visit: Option<Visitor>, context: *mut c_void, valid: &mut u64) -> State {
    let mut header = [0; HEADER_SIZE];
    loop {
        match file.read(&mut header) {
            Ok(0) => return State::Ok,
            Ok(HEADER_SIZE) => (),
            Ok(_) => return State::TornTail,
            Err(state) => return state,
        }
        let [_, length, checksum] = header.as_chunks::<4>().0 else {
            return State::Corrupt;
        };
        let length = u32::from_le_bytes(*length) as usize;
        let checksum = u32::from_le_bytes(*checksum);
        if header[..4] != MAGIC || !(1..=MAX_RECORD).contains(&length) {
            return State::Corrupt;
        }
        let Some(mut buffer) = Buffer::new(length) else {
            return State::Io;
        };
        let data = buffer.bytes();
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
            // SAFETY: The callback contract keeps context live and borrows only this verified record.
            .is_some_and(|visitor| !unsafe { visitor(context, data.as_ptr().cast(), data.len()) })
        {
            return State::Stopped;
        }
    }
}

mod operations;
pub use operations::{anki_journal_append, anki_journal_recover_tail, anki_journal_scan};
