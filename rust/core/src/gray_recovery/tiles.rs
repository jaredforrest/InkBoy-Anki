use super::ROWS;

pub(super) fn flips(diff: u32) -> u32 {
    (diff | (diff >> 1)) & 0x55555555
}
pub(super) fn tiles(word: u32, small: bool) -> u32 {
    if small {
        u32::from(word & 0xffff != 0) | (u32::from(word >> 16 != 0) << 1)
    } else {
        u32::from(word != 0)
    }
}
pub(super) fn neighbors(bits: u32, all: u32) -> u32 {
    (bits | (bits << 1) | (bits >> 1)) & all
}
pub(super) fn spread(bits: &[u32; ROWS], row: usize, rows: usize) -> u32 {
    bits[row]
        | if row != 0 { bits[row - 1] } else { 0 }
        | if row + 1 < rows { bits[row + 1] } else { 0 }
}
pub(super) fn half(small: bool, tile: usize) -> u32 {
    if !small {
        u32::MAX
    } else if tile & 1 != 0 {
        0xffff0000
    } else {
        0xffff
    }
}
pub(super) unsafe fn word(image: *const u8, index: usize) -> u32 {
    unsafe { image.cast::<u32>().add(index).read_unaligned() }
}
pub(super) unsafe fn set_word(image: *mut u8, index: usize, value: u32) {
    unsafe {
        image.cast::<u32>().add(index).write_unaligned(value);
    }
}
