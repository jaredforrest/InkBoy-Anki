//! Reader and rasterizer for IBF1 and IBF2 SD-card fonts.
use crate::target_abi::posix::{SEEK_END, SEEK_SET};
use core::{
    ffi::{CStr, c_char, c_int, c_long, c_void},
    ptr, slice,
};

const ENTRY: usize = 16;
const HEADER: usize = 12;
#[cfg(all(test, unix))]
const FRAME_BYTES: usize = 5000;

unsafe extern "C" {
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fclose(file: *mut c_void) -> c_int;
    fn fread(buffer: *mut c_void, size: usize, count: usize, file: *mut c_void) -> usize;
    fn fseek(file: *mut c_void, offset: c_long, whence: c_int) -> c_int;
    fn ftell(file: *mut c_void) -> c_long;
    fn malloc(size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
}

pub const BODY_BYTES: usize = 200 * 176 / 4;
/// Return false for purely binary cards so legacy decks retain their old
/// presentation path. Rotation reverses pixel pairs, never the bits in a pair.
pub fn orient_body(body: &mut [u8; BODY_BYTES], rotated: bool) -> bool {
    if !body.iter().any(|&b| (b ^ (b >> 1)) & 0x55 != 0) {
        return false;
    }
    if rotated {
        body.reverse();
        for byte in body {
            let b = *byte;
            *byte = (b << 6) | ((b & 12) << 2) | ((b & 48) >> 2) | (b >> 6);
        }
    }
    true
}

pub(crate) struct Surface<'a> {
    pub mono: &'a mut [u8],
    pub shades: Option<&'a mut [u8; BODY_BYTES]>,
}
impl Surface<'_> {
    pub fn clear(&mut self) {
        self.mono.fill(255);
        if let Some(gray) = self.shades.as_mut() {
            gray.fill(0);
        }
    }
    pub fn ink(&mut self, x: usize, y: usize, shade: u8) {
        if shade >= 2 {
            self.mono[y * 25 + x / 8] &= !(0x80 >> (x % 8));
        }
        if let Some(gray) = self.shades.as_mut() {
            let byte = &mut gray[y * 50 + x / 4];
            let shift = 2 * (x % 4);
            if (*byte >> shift) & 3 < shade {
                *byte = (*byte & !(3 << shift)) | (shade << shift);
            }
        }
    }
}

#[repr(C)]
pub struct Font {
    file: *mut c_void,
    index: *mut u8,
    count: u32,
    size: u32,
    file_size: c_long,
    directory: *const c_char,
}
crate::target_abi::layout!(Font, INK_FONT_T_SIZE, INK_FONT_T_ALIGN,
    file => INK_FONT_T_file,
    index => INK_FONT_T_index,
    count => INK_FONT_T_count,
    size => INK_FONT_T_size,
    file_size => INK_FONT_T_file_size,
    directory => INK_FONT_T_directory,
);

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}
fn advance(entry: &[u8]) -> u32 {
    u32::from(u16::from_le_bytes([entry[8], entry[9]]))
}

impl Font {
    /// # Safety
    /// Keep a non-null directory readable and NUL-terminated until the
    /// final open. It is stored by address to preserve the C layout.
    pub(crate) unsafe fn new(directory: *const c_char) -> Self {
        Self {
            file: ptr::null_mut(),
            index: ptr::null_mut(),
            count: 0,
            size: 0,
            file_size: 0,
            directory,
        }
    }
    pub(crate) fn close(&mut self) {
        // SAFETY: the exclusive font owns its open stream and malloc base.
        // Partial opens may leave either null. Clear both after release.
        unsafe {
            if !self.file.is_null() {
                fclose(self.file);
            }
            free(self.index.cast());
        }
        self.file = ptr::null_mut();
        self.index = ptr::null_mut();
        self.count = 0;
        self.size = 0;
    }

    fn read(&self, data: &mut [u8]) -> bool {
        // SAFETY: header and glyph readers borrow a live stream and lend exactly data.len() writable bytes.
        unsafe { fread(data.as_mut_ptr().cast(), 1, data.len(), self.file) == data.len() }
    }

    pub(crate) fn open(&mut self, size: u32) -> bool {
        if !self.file.is_null() && self.size == size {
            return true;
        }
        self.close();
        if self.open_checked(size) {
            true
        } else {
            self.close();
            false
        }
    }
}
mod atlas;
mod drawing;
mod ffi;
pub use ffi::{ink_font_close, ink_font_open, ink_font_width};

#[cfg(all(test, unix))]
mod tests;
