use super::Layout;
use super::groups::{draw_group, measure_group};
use super::{
    Font, Frame, Line, MAX_LINES, NONE, Side, SidePage, Text, center, field, header,
    stacked_quantity, value, wrap,
};

struct WrappedText<'a> {
    text: &'a Text,
    lines: &'a [Line],
}

fn draw_lines(
    font: &mut Font,
    frame: Option<&mut Frame>,
    title: &[u8],
    WrappedText { text, lines }: WrappedText<'_>,
    local: u32,
) -> bool {
    let count = lines.len();
    let Some(frame) = frame else {
        return false;
    };
    if !header(font, frame, title) {
        return false;
    }
    if count == 1
        && (stacked_quantity(font, frame, text, 110, 18..=40)
            || center(font, frame, value(text), 65, 18..=40))
    {
        return true;
    }
    let first = local as usize * 6;
    let rows = (count - first).min(6);
    let y = 39 + (6 - rows) as i32 * 11;
    for (row, line) in lines[first..first + rows].iter().enumerate() {
        if !center(font, frame, line.text(text), y + row as i32 * 22, 18..=18) {
            return false;
        }
    }
    true
}

fn render_field(
    font: &mut Font,
    frame: Option<&mut Frame>,
    title: &[u8],
    text: &Text,
    local: Option<u32>,
) -> Option<(u32, bool)> {
    let mut lines = [Line::default(); MAX_LINES];
    let count = wrap(font, text, 18, &mut lines);
    if count == 0 {
        return None;
    }
    let section_pages = count.div_ceil(6) as u32;
    let Some(local) = local.filter(|p| *p < section_pages) else {
        return Some((section_pages, false));
    };
    draw_lines(
        font,
        frame,
        title,
        WrappedText {
            text,
            lines: &lines[..count],
        },
        local,
    )
    .then_some((section_pages, true))
}

pub(super) fn generic(
    Layout { font, fields, text }: Layout<'_, Text>,
    mut frame: Option<&mut Frame>,
    side: &Side,
    SidePage { answer, page }: SidePage,
    pages: &mut u32,
) -> bool {
    let (mut total, mut drawn, mut i) = (0, false, 0);
    let title = if answer {
        b"ANSWER".as_slice()
    } else {
        b"QUESTION"
    };
    while i < side.count {
        if let Some((last, height)) = measure_group(font, fields, side, i, text) {
            if page == total {
                drawn = draw_group(
                    Layout { font, fields, text },
                    frame.as_deref_mut(),
                    &side.order[i..=last],
                    title,
                    height,
                );
                if !drawn {
                    return false;
                }
            }
            total += 1;
            i = last + 1;
            continue;
        }
        if !field(text, fields, side.order[i]) {
            return false;
        }
        i += 1;
        if text.len == 0 {
            continue;
        }
        let Some((section_pages, rendered)) = render_field(
            font,
            frame.as_deref_mut(),
            title,
            text,
            page.checked_sub(total),
        ) else {
            return false;
        };
        drawn |= rendered;
        total += section_pages;
    }
    *pages = total;
    drawn || page == NONE
}
