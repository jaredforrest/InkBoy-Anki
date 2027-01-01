use super::{Font, Frame, Line, MAX_LINES, SIZES, Scratch, Text, value};

pub(super) fn center(
    font: &mut Font,
    frame: &mut Frame,
    text: &[u32],
    y: i32,
    sizes: core::ops::RangeInclusive<u32>,
) -> bool {
    for size in SIZES.into_iter().rev().filter(|s| sizes.contains(s)) {
        if !font.open(size) {
            return false;
        }
        let width = font.width(text);
        if width <= 184 {
            return font.draw(frame, (200 - width as i32) / 2, y, text);
        }
    }
    false
}
pub(super) fn plain(
    font: &mut Font,
    frame: &mut Frame,
    raw: &[u8],
    (x, y): (i32, i32),
    right: bool,
) -> bool {
    let Some(mut scratch) = Scratch::<1>::new() else {
        return false;
    };
    let [text] = scratch.buffers();
    if !text.clean(raw) || !font.open(10) {
        return false;
    }
    let width = font.width(value(text));
    width <= 184
        && font.draw(
            frame,
            if right { x - width as i32 } else { x },
            y,
            value(text),
        )
}
pub(super) fn line(frame: &mut Frame, start: u32, end: u32, y: u32) {
    if y >= 176 || end >= 200 {
        return;
    }
    for x in start..=end {
        frame.ink(x as usize, y as usize, 3);
    }
}
pub(super) fn header(font: &mut Font, frame: &mut Frame, title: &[u8]) -> bool {
    frame.clear();
    for y in 8..=20 {
        line(frame, 8, 11, y);
    }
    line(frame, 8, 192, 28);
    plain(font, frame, b"ANKI", (17, 7), false) && plain(font, frame, title, (192, 7), true)
}
pub(super) fn wrap(font: &mut Font, text: &Text, size: u32, lines: &mut [Line]) -> usize {
    if !font.open(size) {
        return 0;
    }
    let (mut start, mut count) = (0, 0);
    while start < text.len && count < lines.len() {
        let (mut end, mut space) = (start, start);
        while end < text.len {
            if font.width(&text.text[start..=end]) > 184 {
                break;
            }
            if text.text[end] == 32 {
                space = end;
            }
            end += 1;
        }
        if end == start {
            end += 1;
        } else if end < text.len && space > start {
            end = space;
        }
        lines[count] = Line {
            start,
            length: end - start,
        };
        count += 1;
        start = end;
        while start < text.len && text.text[start] == 32 {
            start += 1;
        }
    }
    if start == text.len { count } else { 0 }
}
pub(super) struct Block {
    size: u32,
    max_lines: usize,
}
impl Block {
    pub(super) fn new(size: u32, max_lines: usize) -> Self {
        Self { size, max_lines }
    }
}
pub(super) fn block(
    font: &mut Font,
    frame: &mut Frame,
    text: &Text,
    y: i32,
    Block { size, max_lines }: Block,
) -> bool {
    let mut lines = [Line::default(); MAX_LINES];
    let count = wrap(font, text, size, &mut lines);
    if (count == 0 && text.len != 0) || count > max_lines {
        return false;
    }
    lines[..count].iter().enumerate().all(|(i, row)| {
        center(
            font,
            frame,
            row.text(text),
            y + i as i32 * (size + 5) as i32,
            size..=size,
        )
    })
}
