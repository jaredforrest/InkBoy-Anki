//! Monochrome firmware UI drawing with orientation-aware pixel placement.
use crate::frame::orientation_rotated;
use core::{
    ffi::{CStr, c_char},
    fmt::{self, Write},
    slice,
};
type Frame = [u8; 5000];
fn pixel(frame: &mut Frame, x: usize, y: usize, white: Option<bool>) {
    if x >= 200 || y >= 200 {
        return;
    }
    let (x, y) = if orientation_rotated() {
        (199 - x, 199 - y)
    } else {
        (x, y)
    };
    let byte = &mut frame[y * 25 + x / 8];
    let mask = 0x80 >> (x % 8);
    match white {
        Some(true) => *byte |= mask,
        Some(false) => *byte &= !mask,
        None => *byte ^= mask,
    }
}
fn black(frame: &mut Frame, x: usize, y: usize) {
    pixel(frame, x, y, Some(false));
}
fn invert_row(frame: &mut Frame, first: usize, last: usize) {
    for y in first..last {
        for x in 5..195 {
            pixel(frame, x, y, None);
        }
    }
}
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
fn glyph(b: u8) -> [u8; 5] {
    match b {
        b'A'..=b'Z' => LETTERS[(b - b'A') as usize],
        b'0' => [62, 81, 73, 69, 62],
        b'1' => [0, 66, 127, 64, 0],
        b'2' => [98, 81, 73, 73, 70],
        b'3' => [34, 65, 73, 73, 54],
        b'4' => [24, 20, 18, 127, 16],
        b'5' => [39, 69, 69, 69, 57],
        b'6' => [62, 73, 73, 73, 50],
        b'7' => [1, 113, 9, 5, 3],
        b'8' => [54, 73, 73, 73, 54],
        b'9' => [6, 73, 73, 73, 62],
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
fn text_at(frame: &mut Frame, mut x: usize, y: usize, text: &[u8], scale: usize) {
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
                    for dy in 0..scale {
                        for dx in 0..scale {
                            black(frame, x + col * scale + dx, y + row * scale + dy);
                        }
                    }
                }
            }
        }
        x += 6 * scale;
    }
}
fn centered(frame: &mut Frame, y: usize, text: &[u8], scale: usize) {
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
fn player_text(frame: &mut Frame, y: usize, text: &[u8], limit: usize, scale: usize) {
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
fn message_lines(frame: &mut Frame, mut y: usize, mut text: &[u8]) -> usize {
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
unsafe fn bytes<'a>(text: *const c_char) -> &'a [u8] {
    if text.is_null() {
        &[]
    } else {
        unsafe { CStr::from_ptr(text) }.to_bytes()
    }
}
unsafe fn frame<'a>(frame: *mut Frame) -> &'a mut Frame {
    unsafe { &mut *frame }
}
struct Label {
    bytes: [u8; 64],
    length: usize,
}
impl Label {
    fn new() -> Self {
        Self {
            bytes: [0; 64],
            length: 0,
        }
    }
    fn text(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}
impl Write for Label {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if self.length + text.len() > 64 {
            return Err(fmt::Error);
        }
        self.bytes[self.length..self.length + text.len()].copy_from_slice(text.as_bytes());
        self.length += text.len();
        Ok(())
    }
}
/// # Safety
/// Frame must be writable and all text arguments valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_message(
    output: *mut Frame,
    title: *const c_char,
    line1: *const c_char,
    line2: *const c_char,
    footer: *const c_char,
) {
    unsafe {
        core::ptr::write_bytes(output, 0, 1);
    }
    let frame = unsafe { frame(output) };
    frame.fill(255);
    let (title, line1, line2, footer) =
        unsafe { (bytes(title), bytes(line1), bytes(line2), bytes(footer)) };
    if cfg!(feature = "gdem") {
        player_text(frame, 35, title, 32, if title.len() <= 16 { 2 } else { 1 });
        let y = message_lines(frame, 63, line1);
        let y = message_lines(frame, y, line2);
        message_lines(frame, y, footer);
    } else {
        centered(frame, 55, title, 2);
        centered(frame, 94, line1, 1);
        centered(frame, 115, line2, 1);
        centered(frame, 180, footer, 1);
    }
}
/// # Safety
/// Frame must be writable and items must contain count valid C string pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_menu(
    output: *mut Frame,
    _title: *const c_char,
    _subtitle: *const c_char,
    items: *const *const c_char,
    count: u32,
    selected: u32,
) {
    unsafe {
        core::ptr::write_bytes(output, 0, 1);
    }
    let frame = unsafe { frame(output) };
    frame.fill(255);
    if count == 0 || selected >= count {
        return;
    }
    let items = unsafe { slice::from_raw_parts(items, count as usize) };
    let scale = if items.iter().any(|&text| unsafe { bytes(text) }.len() > 16) {
        1
    } else {
        2
    };
    let first = (selected as usize / 6) * 6;
    let visible = (items.len() - first).min(6);
    let (height, top, offset, limit, highlight) = if cfg!(feature = "gdem") {
        (
            22,
            40 + (136 - visible * 22) / 2,
            if scale == 2 { 4 } else { 7 },
            if scale == 2 { 16 } else { 32 },
            1,
        )
    } else {
        (
            28,
            (200 - visible * 28) / 2,
            if scale == 2 { 7 } else { 10 },
            if scale == 2 { 16 } else { 30 },
            4,
        )
    };
    for row in 0..visible {
        let y = top + row * height;
        player_text(
            frame,
            y + offset,
            unsafe { bytes(items[first + row]) },
            limit,
            scale,
        );
        if first + row == selected as usize {
            invert_row(frame, y + highlight, y + highlight + 20);
        }
    }
}
/// # Safety
/// Frame must be writable for 5000 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_hud(output: *mut Frame, border: u32) {
    unsafe {
        core::ptr::write_bytes(output, 0, 1);
    }
    let frame = unsafe { frame(output) };
    let black = border == 0;
    frame.fill(if black { 0 } else { 255 });
    if border != 0 && border != 2 {
        return;
    }
    const LOGO: [[u8; 9]; 6] = [
        [127, 127, 28, 28, 28, 28, 28, 127, 127],
        [99, 115, 123, 123, 111, 111, 103, 99, 99],
        [99, 103, 110, 124, 120, 124, 110, 103, 99],
        [126, 127, 99, 99, 126, 127, 99, 127, 126],
        [62, 127, 99, 99, 99, 99, 99, 127, 62],
        [99, 99, 99, 54, 28, 28, 28, 28, 28],
    ];
    let mut left = 47;
    for (letter, glyph) in LOGO.iter().enumerate() {
        if letter == 3 {
            left += 8;
        }
        for (row, &bits) in glyph.iter().enumerate() {
            for col in 0..7 {
                if bits & (0x40 >> col) == 0 {
                    continue;
                }
                let x = left + 2 * (col + (8 - row) / 3);
                let y = 5 + 2 * row;
                for dy in 0..2 {
                    for dx in 0..2 {
                        pixel(frame, x + dx, y + dy, Some(black));
                    }
                }
            }
        }
        left += 16;
    }
}
/// # Safety
/// Frame must be readable and writable for 5000 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_fps(output: *mut Frame, tenths: u32, border: u32) {
    let frame = unsafe { frame(output) };
    let tenths = tenths.min(999);
    let mut label = Label::new();
    let _ = write!(label, "FPS {:2}.{}", tenths / 10, tenths % 10);
    let top = if border == 3 { 190 } else { 172 };
    let (first, last) = if orientation_rotated() {
        (0, 200 - top)
    } else {
        (top, 200)
    };
    frame[first * 25..last * 25].fill(255);
    if border == 3 {
        centered(frame, 192, label.text(), 1);
    } else {
        centered(frame, 180, label.text(), 2);
    }
    if border == 0 {
        for byte in &mut frame[first * 25..last * 25] {
            *byte ^= 255;
        }
    }
}
/// # Safety
/// Frame must be writable for 5000 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_gray_motion_labels(
    output: *mut Frame,
    state: u32,
    paused: bool,
) {
    unsafe {
        core::ptr::write_bytes(output, 0, 1);
    }
    let frame = unsafe { frame(output) };
    frame.fill(255);
    let mut label = Label::new();
    let _ = write!(
        label,
        "GRAYSCALE TEST / {}",
        if paused {
            "PAUSED"
        } else if state == 0 {
            "PREPARE"
        } else if state == 1 {
            "5S SWEEP"
        } else {
            "1S HOLD"
        }
    );
    player_text(frame, 3, label.text(), 32, 1);
    player_text(frame, 16, b"LEFT BG / RIGHT PATCH", 32, 1);
    let names = b"KDLW";
    for bg in 0..4 {
        text_at(frame, 5, 28 + bg * 36 + 14, &names[bg..bg + 1], 1);
        for lane in 0..3 {
            let patch = if lane < bg { lane } else { lane + 1 };
            text_at(
                frame,
                188,
                28 + bg * 36 + lane * 12 + 2,
                &names[patch..patch + 1],
                1,
            );
        }
    }
    player_text(frame, 178, b"BOOT/A PAUSE PWR/START REPLAY", 32, 1);
    player_text(frame, 190, b"SELECT CLEAN HOLD PWR BACK", 32, 1);
}
/// # Safety
/// Frame is writable and value and both items are valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_value_menu(
    output: *mut Frame,
    value: *const c_char,
    items: *const *const c_char,
    selected: u32,
) {
    unsafe {
        core::ptr::write_bytes(output, 0, 1);
    }
    let frame = unsafe { frame(output) };
    frame.fill(255);
    player_text(frame, 65, unsafe { bytes(value) }, 32, 1);
    for row in 0..2 {
        let y = 105 + row * 30;
        player_text(frame, y, unsafe { bytes(*items.add(row)) }, 30, 1);
        if row == selected as usize {
            invert_row(frame, y - 6, y + 14);
        }
    }
}
fn shape(x: i32, y: i32) -> bool {
    if !(1..=11).contains(&y) || !(0..=17).contains(&x) {
        return false;
    }
    match y {
        1 => (4..=13).contains(&x),
        2 => (2..=15).contains(&x),
        3..=8 => (1..=16).contains(&x),
        9 => true,
        10 => x <= 4 || x >= 13,
        _ => (1..=3).contains(&x) || (14..=16).contains(&x),
    }
}
/// # Safety
/// Frame is readable and writable for 5000 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_controller_status(output: *mut Frame, status: u32) {
    let frame = unsafe { frame(output) };
    let labels: [&[u8]; 8] = [
        b"BLE OFF",
        b"BLE WAIT",
        b"BLE",
        b"USB OFF",
        b"USB WAIT",
        b"USB",
        b"USB: PC",
        b"WIRED",
    ];
    let Some(label) = labels.get(status as usize) else {
        return;
    };
    let offset = if cfg!(feature = "gdem") { 16 } else { 0 };
    let connected = matches!(status, 2 | 5 | 7);
    let left = (200 - (20 + label.len() * 6)) / 2;
    if status == 6 {
        for y in 0..10 {
            for x in 0..16 {
                if x == 0 || x == 15 || y == 0 || y == 9 {
                    black(frame, left + x, offset + 10 + y);
                }
            }
        }
        for x in 0..18 {
            black(frame, left + x, offset + 21);
        }
    } else {
        for y in 0..12 {
            for x in 0..18 {
                let body = shape(x as i32, y as i32);
                let outline = body
                    && (!shape(x as i32 - 1, y as i32)
                        || !shape(x as i32 + 1, y as i32)
                        || !shape(x as i32, y as i32 - 1)
                        || !shape(x as i32, y as i32 + 1));
                let controls = (x == 5 && (4..=7).contains(&y))
                    || (y == 5 && (3..=7).contains(&x))
                    || (x == 12 && y == 5)
                    || (x == 14 && y == 7);
                if body
                    && (if connected {
                        !controls
                    } else {
                        outline || controls
                    })
                {
                    black(frame, left + x, offset + 10 + y);
                }
            }
        }
        if !connected {
            for i in 0..16 {
                black(frame, left + 1 + i, offset + 9 + i * 12 / 16);
            }
        }
    }
    text_at(frame, left + 23, offset + 13, label, 1);
}
/// # Safety
/// Frame must be readable and writable for 5000 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_anki_footer(
    output: *mut Frame,
    answer: bool,
    rating: u32,
    page: u32,
    pages: u32,
    replay_audio: bool,
) {
    let frame = unsafe { frame(output) };
    let offset = if orientation_rotated() { 0 } else { 176 * 25 };
    frame[offset..offset + 24 * 25].fill(255);
    for x in 8..192 {
        black(frame, x, 178);
    }
    if !answer || page + 1 < pages {
        let mut count = Label::new();
        let _ = write!(count, "{}/{}", page + 1, pages);
        if !answer {
            text_at(frame, 8, 186, b"BOOT SHOW", 1);
        } else if replay_audio {
            text_at(frame, 8, 186, b"BOOT PLAY", 1);
        }
        centered(frame, 186, count.text(), 1);
        text_at(
            frame,
            140,
            186,
            if answer { b"PWR NEXT" } else { b"PWR PAGE" },
            1,
        );
        return;
    }
    for (i, name) in [b"4 AGAIN".as_slice(), b"3 HARD", b"2 GOOD", b"1 EASY"]
        .iter()
        .enumerate()
    {
        let left = 2 + i * 49;
        text_at(
            frame,
            left + 3,
            if replay_audio { 181 } else { 184 },
            name,
            1,
        );
        if i == rating as usize {
            for x in left + 3..left + 45 {
                black(frame, x, if replay_audio { 189 } else { 196 });
            }
        }
    }
    if replay_audio {
        centered(frame, 192, b"BOOT PLAY", 1);
    }
}
