use super::{Font, Text};
use super::{Frame, c_char, field_count, generic, parse_side, sections, sides};

/// Rendering scratch space tied to the fields of a single card.
/// Structured layouts use four buffers and plain text uses one.
pub(super) struct Layout<'a, T = [Text; 4]> {
    pub(super) font: &'a mut Font,
    pub(super) fields: &'a [u8],
    pub(super) text: &'a mut T,
}

impl Layout<'_> {
    pub(super) fn first(&mut self) -> Layout<'_, Text> {
        Layout {
            font: self.font,
            fields: self.fields,
            text: &mut self.text[0],
        }
    }
}

/// Inputs for a single page of a question or answer.
/// An explicit layout may be null when the layout is embedded in the fields.
pub struct RenderRequest {
    pub directory: *const c_char,
    pub fields: *const c_char,
    pub explicit: *const c_char,
    pub answer: bool,
    pub page: u32,
}

/// Metadata destinations for one render. Null pointers omit optional audio outputs.
pub struct RenderOutputs {
    pub pages: *mut u32,
    pub audio: *mut u32,
    pub audio_source: *mut u32,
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
    mut layout: Layout<'_>,
    frame: &mut Frame,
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
        sections(layout, frame, (side, index), request, media)
    } else {
        let Some(side) = parse_side(side, field_count(layout.fields), index) else {
            return false;
        };
        generic(
            layout.first(),
            Some(frame),
            &side,
            request,
            &mut media.pages,
        )
    }
}
