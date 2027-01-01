//! Generate the grayscale tuning pattern in the emulator's packed format.
use crate::frame::{PACKED_BYTES, orientation_rotated};

pub fn render(packed: &mut [u8; PACKED_BYTES], x: u32, turned: bool) {
    let x = x.min(148) as usize;
    for bg in 0..4 {
        let row = if turned { 3 - bg } else { bg };
        packed[row * 36 * 40..(row + 1) * 36 * 40].fill(((3 - bg) * 85) as u8);
        for lane in 0..3 {
            let shade = 3 - if lane < bg { lane } else { lane + 1 };
            draw_lane(packed, x, bg * 36 + lane * 12 + 2, shade as u8, turned);
        }
    }
}

fn draw_lane(packed: &mut [u8; PACKED_BYTES], x: usize, top: usize, shade: u8, turned: bool) {
    for y in top..top + 8 {
        for xx in x..x + 12 {
            let px = if turned { 159 - xx } else { xx };
            let py = if turned { 143 - y } else { y };
            let index = py * 40 + px / 4;
            let shift = (px % 4) * 2;
            packed[index] = (packed[index] & !(3 << shift)) | (shade << shift);
        }
    }
}

/// # Safety
/// Packed points to a writable complete emulator frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_motion_render(packed: *mut [u8; PACKED_BYTES], x: u32) {
    // SAFETY: The caller retains a full exclusive packed frame or supplies null, which as_mut rejects.
    if let Some(packed) = unsafe { packed.as_mut() } {
        render(packed, x, orientation_rotated());
    }
}
