//! Native DMG pixels are two bits, white zero, leftmost in the low bits.
//! All calibration boundaries are aligned to four pixels.
pub type Pixels = [u8; 40 * 144];
const K: u8 = 0;
const D: u8 = 1;
const L: u8 = 2;
const W: u8 = 3;
const TARGET: [u8; 8] = [D, L, D, L, L, D, D, L];

pub fn bars(pixels: &mut Pixels, step: usize) {
    let left = 12usize.saturating_sub(step);
    for (i, byte) in pixels.iter_mut().enumerate() {
        *byte = (((i % 40 / 10 + left * (i / 40 / 48 + 1)) & 3) * 85) as u8;
    }
}

fn staged(phase: usize, columns: usize, col: usize, row: usize) -> u8 {
    let source = [W, W, K, K, D, L, D, L][row];
    if phase == 0 {
        return source;
    }
    if row < 6 {
        return if col < columns { TARGET[row] } else { source };
    }
    let via = if row == 6 { K } else { W };
    match phase {
        1 => source,
        2 => via,
        _ if col < columns => TARGET[row],
        _ => via,
    }
}

fn matched(phase: usize, col: usize, row: usize) -> u8 {
    if !matches!(col, 0 | 3 | 4) {
        return TARGET[row];
    }
    match phase {
        0 => [W, W, D, L, D, L, D, L][row],
        1 => [W, W, W, K, D, L, K, W][row],
        _ => TARGET[row],
    }
}

/// Leftmost columns are settled controls. Matched test columns follow
/// separate source and reversal histories before reaching the same target.
pub fn grid(pixels: &mut Pixels, phase: usize, columns: Option<usize>) {
    for (i, byte) in pixels.iter_mut().enumerate() {
        let col = i % 40 / 4;
        let row = i / 40 / 18;
        let shade = if col < 4 {
            col as u8
        } else if let Some(count) = columns {
            staged(phase, count, col - 4, row)
        } else {
            matched(phase, col - 4, row)
        };
        *byte = (3 - shade) * 85;
    }
}

pub fn whites(pixels: &mut Pixels, step: usize) {
    for (i, byte) in pixels.iter_mut().enumerate() {
        let row = i / 40 / 36;
        *byte = if i % 40 / 5 < step.saturating_sub(1) {
            0
        } else if row == 3 && step > 0 {
            255
        } else {
            (3 - row as u8) * 85
        };
    }
}

pub fn motion(elapsed: i64, freeze: bool) -> (u32, u32) {
    if elapsed < 1_000_000 {
        return (0, 0);
    }
    let moving = elapsed - 1_000_000;
    if freeze {
        return (0, (moving * 60 / 1_000_000).min(110) as u32);
    }
    let phase = moving % 6_000_000;
    if phase >= 5_000_000 {
        (2, 148)
    } else {
        (1, (phase * 148 / 5_000_000) as u32)
    }
}

pub fn frame_time(frames: u32) -> i64 {
    const NUM: i64 = 70_224 * 1_000_000;
    const HZ: i64 = 4_194_304;
    let n = i64::from(frames);
    n * (NUM / HZ) + n * (NUM % HZ) / HZ
}

pub fn next_image(deadline: i64, now: i64) -> i64 {
    const PERIOD: i64 = 33_334;
    if deadline == 0 {
        now + PERIOD
    } else if now < deadline {
        deadline
    } else {
        deadline + ((now - deadline) / PERIOD + 1) * PERIOD
    }
}
