use super::{Frame, square};

const LETTERS: [[u8; 5]; 26] = [
    [126, 9, 9, 9, 126],
    [127, 73, 73, 73, 54],
    [62, 65, 65, 65, 34],
    [127, 65, 65, 34, 28],
    [127, 73, 73, 73, 65],
    [127, 9, 9, 9, 1],
    [62, 65, 73, 73, 122],
    [127, 8, 8, 8, 127],
    [65, 65, 127, 65, 65],
    [32, 64, 65, 63, 1],
    [127, 8, 20, 34, 65],
    [127, 64, 64, 64, 64],
    [127, 2, 12, 2, 127],
    [127, 4, 8, 16, 127],
    [62, 65, 65, 65, 62],
    [127, 9, 9, 9, 6],
    [62, 65, 81, 33, 94],
    [127, 9, 25, 41, 70],
    [38, 73, 73, 73, 50],
    [1, 1, 127, 1, 1],
    [63, 64, 64, 64, 63],
    [31, 32, 64, 32, 31],
    [63, 64, 56, 64, 63],
    [99, 20, 8, 20, 99],
    [3, 4, 120, 4, 3],
    [97, 81, 73, 69, 67],
];
const DIGITS: [[u8; 5]; 10] = [
    [62, 81, 73, 69, 62],
    [0, 66, 127, 64, 0],
    [98, 81, 73, 73, 70],
    [34, 65, 73, 73, 54],
    [24, 20, 18, 127, 16],
    [39, 69, 69, 69, 57],
    [62, 73, 73, 73, 50],
    [1, 113, 9, 5, 3],
    [54, 73, 73, 73, 54],
    [6, 73, 73, 73, 62],
];
fn glyph(b: u8) -> [u8; 5] {
    match b {
        b'A'..=b'Z' => LETTERS[(b - b'A') as usize],
        b'0'..=b'9' => DIGITS[(b - b'0') as usize],
        b'-' => [8; 5],
        b':' => [0, 0, 20, 0, 0],
        b'/' => [64, 32, 8, 2, 1],
        b'.' => [0, 0, 64, 0, 0],
        b'>' => [65, 34, 20, 8, 0],
        b'_' => [64; 5],
        b'*' => [20, 8, 62, 8, 20],
        b'=' => [20; 5],
        _ => [0; 5],
    }
}
pub(super) fn text_at(frame: &mut Frame, mut x: usize, y: usize, text: &[u8], scale: usize) {
    if text.is_empty()
        || scale == 0
        || text.len() > 200 / (6 * scale)
        || y + 7 * scale > 200
        || x + (text.len() * 6 - 1) * scale > 200
    {
        return;
    }
    for &b in text {
        for (col, value) in glyph(b).into_iter().enumerate() {
            for row in 0..7 {
                if value & (1 << row) != 0 {
                    square(frame, x + col * scale, y + row * scale, scale, false);
                }
            }
        }
        x += 6 * scale;
    }
}
pub(super) fn centered(frame: &mut Frame, y: usize, text: &[u8], scale: usize) {
    if text.is_empty() || scale == 0 || text.len() > 200 / (6 * scale) {
        return;
    }
    text_at(
        frame,
        (200 - (text.len() * 6 - 1) * scale) / 2,
        y,
        text,
        scale,
    );
}
pub(super) fn player_text(frame: &mut Frame, y: usize, text: &[u8], limit: usize, scale: usize) {
    let mut clipped = [0; 32];
    let length = text.len().min(limit).min(32);
    for (i, &b) in text[..length].iter().enumerate() {
        clipped[i] = if (32..127).contains(&b) {
            b.to_ascii_uppercase()
        } else {
            b'-'
        };
    }
    centered(frame, y, &clipped[..length], scale);
}
pub(super) fn message_lines(frame: &mut Frame, mut y: usize, mut text: &[u8]) -> usize {
    while !text.is_empty() && y <= 150 {
        let mut length = text.len();
        if length > 32 {
            length = 32;
            if let Some(split) = (1..=32).rev().find(|&i| text[i] == b' ') {
                length = split;
            }
        }
        player_text(frame, y, &text[..length], 32, 1);
        y += 16;
        text = &text[length..];
        while text.first() == Some(&b' ') {
            text = &text[1..];
        }
    }
    y
}
