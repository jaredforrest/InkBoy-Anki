use super::{
    Frame, Label, Write, centered, frame, orientation_rotated, player_text, square, text_at,
};

/// # Safety
/// Frame must be writable for 5000 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_hud(output: *mut Frame, border: u32) {
    let black = border == 0;
    // SAFETY: HUD drawing owns the full writable frame and initializes it with the border color.
    let frame = unsafe { super::clear_frame(output, if black { 0 } else { 255 }) };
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
                square(frame, x, y, 2, black);
            }
        }
        left += 16;
    }
}
/// # Safety
/// Frame must be readable and writable for 5000 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_fps(output: *mut Frame, tenths: u32, border: u32) {
    // SAFETY: The frame is initialized and exclusively held while the FPS strip is updated.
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
    // SAFETY: The display owner provides the complete writable output frame for this draw.
    let frame = unsafe { super::clear_frame(output, 255) };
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
