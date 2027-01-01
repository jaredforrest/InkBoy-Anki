use super::{Image, ROWS, Words};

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
pub(super) fn mark(word: &mut [u8; 4], bits: u32) {
    *word = (u32::from_ne_bytes(*word) | bits).to_ne_bytes();
}

pub(super) fn copy_anchor(anchor: &mut Words, image: &Image) {
    for (dst, src) in anchor.iter_mut().zip(image) {
        *dst = u32::from_ne_bytes(*src);
    }
}
