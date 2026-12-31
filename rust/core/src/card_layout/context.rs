use super::Layout;
use super::drawing::Block;
use super::{
    Font, Frame, Line, MAX_LINES, Section, SectionPage, Text, block, center, field, heading, label,
    wrap,
};

const CONTEXT_SIZES: [u32; 3] = [24, 14, 12];
const CONTEXT_ROWS: [usize; 3] = [4, 6, 6];
pub(super) fn context_lines(
    font: &mut Font,
    fields: &[u8],
    section: &Section,
    text: &mut [Text; 4],
) -> Option<[usize; 3]> {
    let mut counts = [0; 3];
    let mut lines = [Line::default(); MAX_LINES];
    for i in 0..3 {
        if !field(&mut text[i], fields, section.fields[i]) {
            return None;
        }
        counts[i] = wrap(font, &text[i], CONTEXT_SIZES[i], &mut lines);
        if text[i].len != 0 && counts[i] == 0 {
            return None;
        }
    }
    Some(counts)
}
pub(super) fn context_pages(counts: [usize; 3]) -> (u32, [u32; 3], bool) {
    let separate = counts.iter().any(|&n| n > 2);
    let pages = core::array::from_fn(|i| counts[i].div_ceil(CONTEXT_ROWS[i]) as u32);
    (
        if counts[0] == 0 {
            0
        } else if separate {
            pages.iter().sum()
        } else {
            1
        },
        pages,
        separate,
    )
}
pub(super) fn render_context(
    Layout { font, fields, text }: Layout<'_>,
    frame: &mut Frame,
    section: &Section,
    position: SectionPage,
) -> bool {
    let Some(counts) = context_lines(font, fields, section, text) else {
        return false;
    };
    let (count, pages, separate) = context_pages(counts);
    if count == 0 {
        return false;
    }
    if separate {
        let mut page = position.local;
        let mut group = 0;
        while group < 2 && page >= pages[group] {
            page -= pages[group];
            group += 1;
        }
        let size = CONTEXT_SIZES[group];
        let rows = CONTEXT_ROWS[group];
        let mut lines = [Line::default(); MAX_LINES];
        let count = wrap(font, &text[group], size, &mut lines);
        if count == 0 || !heading(font, frame, label(section, group), &position) {
            return false;
        }
        let start = page as usize * rows;
        for (i, row) in lines[start..count.min(start + rows)].iter().enumerate() {
            if !center(
                font,
                frame,
                row.text(&text[group]),
                39 + i as i32 * (size + 7) as i32,
                size..=size,
            ) {
                return false;
            }
        }
        true
    } else {
        heading(font, frame, label(section, 3), &position)
            && (block(font, frame, &text[0], 39, Block::new(24, 2))
                || block(font, frame, &text[0], 39, Block::new(18, 2)))
            && block(font, frame, &text[1], 106, Block::new(14, 2))
            && block(font, frame, &text[2], 146, Block::new(12, 2))
    }
}
