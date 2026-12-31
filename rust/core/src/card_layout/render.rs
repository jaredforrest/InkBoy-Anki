use super::{Font, Frame, Text, c_char, field_count, generic, parse_side, sections, sides};

/// Inputs for a single page of a question or answer.
/// An explicit layout may be null when the layout is embedded in the fields.
pub struct RenderRequest {
    pub directory: *const c_char,
    pub fields: *const c_char,
    pub explicit: *const c_char,
    pub answer: bool,
    pub page: u32,
}

#[derive(Clone, Copy)]
pub(super) struct SidePage {
    pub(super) answer: bool,
    pub(super) page: u32,
}

pub(super) struct SectionPage {
    pub(super) local: u32,
    pub(super) global: u32,
    pub(super) total: u32,
}

pub(super) struct Media {
    pub(super) pages: u32,
    pub(super) sound: u32,
    pub(super) source: u32,
}

pub(super) fn render_side(
    font: &mut Font,
    frame: &mut Frame,
    text: &mut [Text; 4],
    fields: &[u8],
    (raw, index): (&[u8], u32),
    request: SidePage,
    media: &mut Media,
) -> bool {
    let structured = raw.starts_with(b"inkboy:v2:");
    let Some((front, back)) = sides(raw, if structured { 2 } else { 1 }) else {
        return false;
    };
    let side = if request.answer { back } else { front };
    if structured {
        sections(font, frame, text, fields, (side, index), request, media)
    } else {
        let Some(side) = parse_side(side, field_count(fields), index) else {
            return false;
        };
        generic(
            font,
            Some(frame),
            fields,
            &side,
            request,
            &mut media.pages,
            &mut text[0],
        )
    }
}
