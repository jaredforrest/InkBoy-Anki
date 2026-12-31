use super::{Font, Frame, Line, MAX_LINES, Side, Text, center, field, header, wrap};

fn grouped_height(
    font: &mut Font,
    fields: &[u8],
    order: &[u32],
    text: &mut Text,
    mut frame: Option<&mut Frame>,
    y: i32,
) -> u32 {
    let (mut height, mut shown) = (0, 0);
    for &ordinal in order {
        if !field(text, fields, ordinal) {
            return 0;
        }
        if text.len == 0 {
            continue;
        }
        let size = if shown == 0 {
            28
        } else if shown == 1 {
            18
        } else {
            14
        };
        let mut lines = [Line::default(); MAX_LINES];
        let rows = wrap(font, text, size, &mut lines);
        if rows == 0 {
            return 0;
        }
        if shown != 0 {
            height += 7;
        }
        let stride = size + 4;
        if height + rows as u32 * stride > 136 {
            return 0;
        }
        if let Some(frame) = frame.as_deref_mut() {
            for (row, line) in lines[..rows].iter().enumerate() {
                if !center(
                    font,
                    frame,
                    line.text(text),
                    y + height as i32 + row as i32 * stride as i32,
                    size,
                    size,
                ) {
                    return 0;
                }
            }
        }
        height += rows as u32 * stride;
        shown += 1;
    }
    height
}
pub(super) fn draw_group(
    font: &mut Font,
    frame: Option<&mut Frame>,
    fields: &[u8],
    order: &[u32],
    text: &mut Text,
    title: &[u8],
    height: u32,
) -> bool {
    let Some(frame) = frame else {
        return false;
    };
    if !header(font, frame, title)
        || grouped_height(
            font,
            fields,
            order,
            text,
            Some(frame),
            34 + (140 - height as i32) / 2,
        ) == 0
    {
        return false;
    }
    true
}

pub(super) fn measure_group(
    font: &mut Font,
    fields: &[u8],
    side: &Side,
    i: usize,
    text: &mut Text,
) -> Option<(usize, u32)> {
    let mut last = i;
    while last + 1 < side.count && side.joined[last] {
        last += 1;
    }
    if last == i {
        return None;
    }
    let height = grouped_height(font, fields, &side.order[i..=last], text, None, 0);
    (height != 0).then_some((last, height))
}
