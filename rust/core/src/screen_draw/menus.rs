use super::{
    Frame, Label, Write, black, bytes, c_char, centered, frame, invert_row, message_lines,
    orientation_rotated, player_text, slice, text_at,
};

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
    // SAFETY: The display owner provides the complete writable output frame for this draw.
    let frame = unsafe { super::clear_frame(output, 255) };
    let (title, line1, line2, footer) =
        // SAFETY: The caller retains the message strings separately from the output image.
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
pub unsafe extern "C" fn screen_draw_rows(
    output: *mut Frame,
    _title: *const c_char,
    _subtitle: *const c_char,
    rows: crate::menu_transfer::MenuRows,
    selected: u32,
) {
    let crate::menu_transfer::MenuRows { items, count } = rows;
    // SAFETY: The display owner provides the complete writable output frame for this draw.
    let frame = unsafe { super::clear_frame(output, 255) };
    if count == 0 || selected >= count {
        return;
    }
    // SAFETY: The caller supplies count readable label pointers disjoint from the writable output.
    let items = unsafe { slice::from_raw_parts(items, count as usize) };
    // SAFETY: The menu retains each terminated label throughout the width calculation.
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
            // SAFETY: The visible count is bounded by the remaining items and each label outlives drawing.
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
/// Frame is writable and value and both items are valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_value_menu(
    output: *mut Frame,
    value: *const c_char,
    items: *const *const c_char,
    selected: u32,
) {
    // SAFETY: The display owner provides the complete writable output frame for this draw.
    let frame = unsafe { super::clear_frame(output, 255) };
    // SAFETY: The value is a caller-owned string retained across this draw.
    player_text(frame, 65, unsafe { bytes(value) }, 32, 1);
    for row in 0..2 {
        let y = 105 + row * 30;
        // SAFETY: The value menu always receives two terminated labels and row is zero or one.
        player_text(frame, y, unsafe { bytes(*items.add(row)) }, 30, 1);
        if row == selected as usize {
            invert_row(frame, y - 6, y + 14);
        }
    }
}
/// # Safety
/// Frame must be readable and writable for 5000 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_review_footer(
    output: *mut Frame,
    controls: &crate::review_controls::ReviewControls,
    replay_audio: bool,
) {
    let crate::review_controls::ReviewControls {
        answer,
        rating,
        page,
        pages,
        ..
    } = *controls;
    // SAFETY: The caller retains an initialized exclusive image for the footer overlay.
    let frame = unsafe { frame(output) };
    let offset = if orientation_rotated() { 0 } else { 176 * 25 };
    frame[offset..offset + 24 * 25].fill(255);
    for x in 8..192 {
        black(frame, x, 178);
    }
    let page_number = page.saturating_add(1);
    if !answer || page_number < pages {
        let mut count = Label::new();
        let _ = write!(count, "{}/{}", page_number, pages);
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
