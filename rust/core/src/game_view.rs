//! E-paper viewport scaling and ordered dithering of packed emulator frames.
//! Called by one display task, as required by the original interface.
use core::{ffi::c_void, ptr, slice};
const ROW: usize = 50;
const HEIGHT: usize = 180;
const CACHE: usize = 10000;
static mut SCALED: [u8; ROW * HEIGHT] = [0; ROW * HEIGHT];
static mut PREVIOUS: *mut u8 = ptr::null_mut();
static mut VALID: bool = false;
use crate::viewport::{FILL, View};
unsafe extern "C" {
    fn heap_caps_malloc(size: usize, caps: u32) -> *mut c_void;
}
const fn dither_lookup() -> [[u8; 256]; 4] {
    let bayer = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let threshold = [0, 5, 11, 16];
    let mut table = [[0; 256]; 4];
    let mut y = 0;
    while y < 4 {
        let mut byte = 0;
        while byte < 256 {
            let mut x = 0;
            while x < 4 {
                if bayer[y][x] >= threshold[(byte >> (x * 2)) & 3] {
                    table[y][byte] |= 8 >> x;
                }
                x += 1;
            }
            byte += 1;
        }
        y += 1;
    }
    table
}
static LOOKUP: [[u8; 256]; 4] = dither_lookup();
#[unsafe(no_mangle)]
pub extern "C" fn game_view_reset() {
    unsafe {
        VALID = false;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_view_scale(packed: *const u8) -> *const u8 {
    let scaled = ptr::addr_of_mut!(SCALED).cast::<u8>();
    for y in 0..HEIGHT {
        let dst = unsafe { scaled.add(y * ROW) };
        if y % 5 == 1 {
            unsafe {
                ptr::copy_nonoverlapping(dst.sub(ROW), dst, ROW);
            }
            continue;
        }
        let src = unsafe { slice::from_raw_parts(packed.add(y * 4 / 5 * 40), 40) };
        let dst = unsafe { slice::from_raw_parts_mut(dst, ROW) };
        for (byte, output) in dst.iter_mut().enumerate() {
            let mut value = 0;
            for pixel in 0..4 {
                let sx = (byte * 4 + pixel) * 4 / 5;
                value |= ((src[sx / 4] >> ((sx % 4) * 2)) & 3) << (pixel * 2);
            }
            *output = value;
        }
    }
    scaled
}
unsafe fn row_changed(image: *const u8, y: usize) -> bool {
    unsafe {
        if PREVIOUS.is_null() {
            PREVIOUS = heap_caps_malloc(CACHE, (1 << 10) | (1 << 2)).cast();
            if PREVIOUS.is_null() {
                PREVIOUS = heap_caps_malloc(CACHE, 1 << 2).cast();
            }
            if PREVIOUS.is_null() {
                return true;
            }
            VALID = false;
        }
        let line = slice::from_raw_parts(image.add(y * ROW), ROW);
        let old = slice::from_raw_parts_mut(PREVIOUS.add(y * ROW), ROW);
        if VALID && old == line {
            return false;
        }
        old.copy_from_slice(line);
        true
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_view_convert_fast_view(
    image: *const u8,
    panel: *mut u8,
    view: View,
) -> u32 {
    let mut rows = 0;
    for y in 0..usize::from(view.height) {
        if !unsafe { row_changed(image, y) } {
            continue;
        }
        rows += 1;
        let line = unsafe { slice::from_raw_parts(image.add(y * ROW), ROW) };
        let dest =
            unsafe { slice::from_raw_parts_mut(panel.add((y + usize::from(view.y)) * 25), 25) };
        let map = &LOOKUP[y & 3];
        for x in 0..25 {
            dest[x] = (map[line[2 * x] as usize] << 4) | map[line[2 * x + 1] as usize];
        }
    }
    unsafe {
        VALID = true;
    }
    rows
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_view_convert_fast(image: *const u8, panel: *mut u8) -> u32 {
    unsafe { game_view_convert_fast_view(image, panel, FILL) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_view_prepare_gray_view(
    image: *const u8,
    panel: *mut u8,
    view: View,
) -> u32 {
    let mut rows = 0;
    for y in 0..usize::from(view.height) {
        rows += u32::from(unsafe { row_changed(image, y) });
    }
    unsafe {
        ptr::write_bytes(
            panel.add(usize::from(view.y) * 25),
            0,
            usize::from(view.height) * 25,
        );
        VALID = true;
    }
    rows
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_view_prepare_gray(image: *const u8, panel: *mut u8) -> u32 {
    unsafe { game_view_prepare_gray_view(image, panel, FILL) }
}
