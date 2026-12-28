//! Reader and rasterizer for IBF1 and IBF2 SD-card fonts.
use crate::target_abi::posix::{SEEK_END, SEEK_SET};
use core::{
    ffi::{CStr, c_char, c_int, c_long, c_void},
    ptr, slice,
};

const ENTRY: usize = 16;
const HEADER: usize = 12;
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
    u32::from_le_bytes(bytes[..4].try_into().unwrap())
}
fn advance(entry: &[u8]) -> u32 {
    u32::from(u16::from_le_bytes([entry[8], entry[9]]))
}

impl Font {
    pub(crate) fn new(directory: *const c_char) -> Self {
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

    fn path(&self, size: u32) -> Option<[u8; 256]> {
        if self.directory.is_null() {
            return None;
        }
        let directory = unsafe { CStr::from_ptr(self.directory) }.to_bytes();
        let mut digits = [0u8; 10];
        let mut value = size;
        let mut cursor = digits.len();
        loop {
            cursor -= 1;
            digits[cursor] = b'0' + (value % 10) as u8;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        let parts = [directory, b"/font-", &digits[cursor..], b".ibf"];
        let mut path = [0u8; 256];
        let mut used = 0;
        for part in parts {
            if part.len() >= path.len() - used {
                return None;
            }
            path[used..used + part.len()].copy_from_slice(part);
            used += part.len();
        }
        Some(path)
    }

    fn read(&self, data: &mut [u8]) -> bool {
        unsafe { fread(data.as_mut_ptr().cast(), 1, data.len(), self.file) == data.len() }
    }

    fn open_checked(&mut self, size: u32) -> bool {
        let Some(path) = self.path(size) else {
            return false;
        };
        self.file = unsafe { fopen(path.as_ptr().cast(), c"rb".as_ptr()) };
        if self.file.is_null() {
            return false;
        }
        if unsafe { fseek(self.file, 0, SEEK_END) } != 0 {
            return false;
        }
        self.file_size = unsafe { ftell(self.file) };
        let mut header = [0; HEADER];
        if self.file_size < HEADER as c_long
            || unsafe { fseek(self.file, 0, SEEK_SET) } != 0
            || !self.read(&mut header)
            || (header[..4] != *b"IBF1" && header[..4] != *b"IBF2")
            || word(&header[4..]) != size
        {
            return false;
        }
        self.count = word(&header[8..]);
        if !(1..=65536).contains(&self.count) {
            return false;
        }
        let bytes = self.count as usize * ENTRY;
        let Some(bitmap_bytes) = (self.file_size as usize).checked_sub(HEADER + bytes) else {
            return false;
        };
        self.index = unsafe { malloc(bytes) }.cast();
        if self.index.is_null() {
            return false;
        }
        if unsafe { fread(self.index.cast(), 1, bytes, self.file) } != bytes {
            return false;
        }
        let two_bit = header[..4] == *b"IBF2";
        let index = unsafe { slice::from_raw_parts_mut(self.index, bytes) };
        let mut previous = None;
        for entry in index.as_chunks_mut::<ENTRY>().0 {
            // Cache the validated format in a reserved byte of the RAM index.
            // Never trust the file's reserved bytes or change the C Font ABI.
            entry[14] = u8::from(two_bit);
            let code = word(entry);
            if previous.is_some_and(|prev| code <= prev) {
                return false;
            }
            previous = Some(code);
            let length =
                (entry[10] as usize).div_ceil(if two_bit { 4 } else { 8 }) * entry[11] as usize;
            let offset = word(&entry[4..]) as usize;
            if offset > bitmap_bytes || length > bitmap_bytes - offset {
                return false;
            }
        }
        self.size = size;
        true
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

    fn find(&self, code: u32) -> Option<&[u8]> {
        if self.index.is_null() {
            return None;
        }
        let index = unsafe { slice::from_raw_parts(self.index, self.count as usize * ENTRY) };
        let (mut low, mut high) = (0, self.count as usize);
        while low < high {
            let middle = low + (high - low) / 2;
            let entry = &index[middle * ENTRY..(middle + 1) * ENTRY];
            match word(entry).cmp(&code) {
                core::cmp::Ordering::Equal => return Some(entry),
                core::cmp::Ordering::Less => low = middle + 1,
                core::cmp::Ordering::Greater => high = middle,
            }
        }
        if code == u32::from(b'?') {
            None
        } else {
            self.find(u32::from(b'?'))
        }
    }

    pub(crate) fn width(&self, text: &[u32]) -> u32 {
        text.iter()
            .filter_map(|&code| self.find(code))
            .fold(0u32, |width, entry| width.wrapping_add(advance(entry)))
    }

    pub(crate) fn draw(&self, frame: &mut Surface, mut x: i32, y: i32, text: &[u32]) -> bool {
        if self.file.is_null() || self.index.is_null() {
            return false;
        }
        for &code in text {
            let Some(entry) = self.find(code) else {
                return false;
            };
            let (width, height) = (entry[10] as usize, entry[11] as usize);
            let two_bit = entry[14] != 0;
            let stride = width.div_ceil(if two_bit { 4 } else { 8 });
            let offset = HEADER + self.count as usize * ENTRY + word(&entry[4..]) as usize;
            if unsafe { fseek(self.file, offset as c_long, SEEK_SET) } != 0 {
                return false;
            }
            // IBF widths are u8. Reuse one maximum-width row of scratch
            // space for several narrow rows, without reading into the next glyph.
            let mut batch = [0; 64];
            let rows = batch.len() / stride.max(1);
            for row in 0..height {
                let slot = row % rows;
                if slot == 0 && !self.read(&mut batch[..rows.min(height - row) * stride]) {
                    return false;
                }
                let bits = &batch[slot * stride..][..stride];
                for col in 0..width {
                    let ink = if two_bit {
                        (bits[col / 4] >> (2 * (col % 4))) & 3
                    } else if bits[col / 8] & (0x80 >> (col % 8)) == 0 {
                        3
                    } else {
                        0
                    };
                    if ink != 0 {
                        let px = x + i32::from(entry[12] as i8) + col as i32;
                        let py = y + i32::from(entry[13] as i8) + row as i32;
                        if (0..200).contains(&px) && (0..176).contains(&py) {
                            frame.ink(px as usize, py as usize, ink);
                        }
                    }
                }
            }
            x += advance(entry) as i32;
        }
        true
    }
}

/// # Safety
/// Font must point to a valid initialized Font.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_font_close(font: *mut Font) {
    if let Some(font) = unsafe { font.as_mut() } {
        font.close();
    }
}

/// # Safety
/// Font must point to a valid initialized Font.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_font_open(font: *mut Font, size: u32) -> bool {
    unsafe { font.as_mut() }.is_some_and(|font| font.open(size))
}

/// # Safety
/// Font must be initialized and text readable for length codepoints.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_font_width(font: *mut Font, text: *const u32, length: usize) -> u32 {
    let Some(font) = (unsafe { font.as_ref() }) else {
        return 0;
    };
    if length == 0 || text.is_null() {
        return 0;
    }
    font.width(unsafe { slice::from_raw_parts(text, length) })
}

/// # Safety
/// Font must be initialized, frame writable for 5000 bytes, and text readable for length codepoints.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_font_draw(
    font: *mut Font,
    frame: *mut u8,
    x: i32,
    y: i32,
    text: *const u32,
    length: usize,
) -> bool {
    let Some(font) = (unsafe { font.as_ref() }) else {
        return false;
    };
    if frame.is_null() || (length != 0 && text.is_null()) {
        return false;
    }
    let text = if length == 0 {
        &[]
    } else {
        unsafe { slice::from_raw_parts(text, length) }
    };
    font.draw(
        &mut Surface {
            mono: unsafe { slice::from_raw_parts_mut(frame, FRAME_BYTES) },
            shades: None,
        },
        x,
        y,
        text,
    )
}

#[cfg(all(test, unix))]
#[test]
fn batched_rows_preserve_padding_and_short_final_batch() {
    extern crate std;
    use std::{ffi::CString, fs, os::unix::ffi::OsStrExt};

    let dir = std::env::temp_dir().join(std::format!("ibf-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = CString::new(dir.as_os_str().as_bytes()).unwrap();
    // 17 pixels occupy three bytes. Twenty-one rows fit, with one left at EOF.
    let mut file = b"IBF1\x10\0\0\0\x01\0\0\0".to_vec();
    file.extend_from_slice(b"A\0\0\0\0\0\0\0\x11\0\x11\x16\0\0\0\0");
    let mut expected = [255; FRAME_BYTES];
    for row in 0..22 {
        file.extend_from_slice(&[row as u8, 255, 0]);
        expected[25 * row] = row as u8;
        expected[25 * row + 2] = 127;
    }
    fs::write(dir.join("font-16.ibf"), file).unwrap();
    let mut font = Font::new(path.as_ptr());
    let mut frame = [255; FRAME_BYTES];
    assert!(font.open(16));
    assert!(font.draw(
        &mut Surface {
            mono: &mut frame,
            shades: None
        },
        0,
        0,
        &[65]
    ));
    font.close();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(frame, expected);
}

#[cfg(all(test, unix))]
#[test]
fn ibf2_max_width_clipping_overlap_and_truncation() {
    extern crate std;
    use std::{ffi::CString, fs, os::unix::ffi::OsStrExt};
    let dir = std::env::temp_dir().join(std::format!("ibf2-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = CString::new(dir.as_os_str().as_bytes()).unwrap();
    let mut file = b"IBF2\x10\0\0\0\x01\0\0\0".to_vec();
    file.extend_from_slice(b"A\0\0\0\0\0\0\0\xff\0\xff\x02\0\0\0\0");
    file.extend_from_slice(&[0xe4; 128]);
    let name = dir.join("font-16.ibf");
    fs::write(&name, &file).unwrap();
    let mut font = Font::new(path.as_ptr());
    assert!(font.open(16));
    let mut binary = [255; FRAME_BYTES];
    let mut gray = [0; BODY_BYTES];
    let mut surface = Surface {
        mono: &mut binary,
        shades: Some(&mut gray),
    };
    surface.ink(1, 175, 3);
    assert!(font.draw(&mut surface, 0, 175, &[65]));
    assert_eq!(binary[175 * 25], 0x8c);
    assert_eq!(gray[175 * 50], 0xec);
    assert_eq!(gray[BODY_BYTES - 1], 0xe4);
    assert!(binary[4400..].iter().all(|&b| b == 255));
    font.close();
    file.pop();
    fs::write(name, file).unwrap();
    assert!(!font.open(16));
    fs::remove_dir_all(dir).unwrap();
}
