use super::{
    Font, Frame, Line, MAX_LINES, Section, SectionPage, Text, Write, center, field, fmt, header,
    line, value, wrap,
};

pub(super) fn detail_lines(
    font: &mut Font,
    fields: &[u8],
    section: &Section,
    text: &mut [Text; 4],
    lines: &mut [Line],
) -> Option<usize> {
    if !field(&mut text[0], fields, section.fields[0])
        || text[0].len == 0
        || !field(&mut text[1], fields, section.fields[1])
        || !field(&mut text[2], fields, section.fields[2])
        || (text[2].len == 0 && !field(&mut text[2], fields, section.fields[3]))
    {
        return None;
    }
    let count = wrap(font, &text[2], 16, lines);
    (count != 0 || text[2].len == 0).then_some(count)
}
pub(super) fn label(section: &Section, index: usize) -> &[u8] {
    let bytes = &section.labels[index];
    &bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())]
}
struct Heading {
    bytes: [u8; 64],
    len: usize,
}
impl Write for Heading {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.len + s.len();
        if end >= self.bytes.len() {
            return Err(fmt::Error);
        }
        self.bytes[self.len..end].copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}
pub(super) fn heading(
    font: &mut Font,
    frame: &mut Frame,
    label: &[u8],
    position: &SectionPage,
) -> bool {
    let mut heading = Heading {
        bytes: [0; 64],
        len: 0,
    };
    let Ok(label) = core::str::from_utf8(label) else {
        return false;
    };
    if write!(
        &mut heading,
        "{} {}/{}",
        label,
        position.global + 1,
        position.total
    )
    .is_err()
    {
        return false;
    }
    header(font, frame, &heading.bytes[..heading.len])
}
pub(super) fn render_detail(
    font: &mut Font,
    frame: &mut Frame,
    text: &mut [Text; 4],
    fields: &[u8],
    section: &Section,
    position: SectionPage,
) -> bool {
    let mut lines = [Line::default(); MAX_LINES];
    let Some(count) = detail_lines(font, fields, section, text, &mut lines) else {
        return false;
    };
    if !heading(font, frame, label(section, 0), &position) {
        return false;
    }
    if position.local == 0 {
        let compact = count >= 3;
        if !center(
            font,
            frame,
            value(&text[0]),
            35,
            if compact { 40 } else { 48 },
            24,
        ) || !center(
            font,
            frame,
            value(&text[1]),
            if compact { 82 } else { 91 },
            20,
            12,
        ) {
            return false;
        }
        line(frame, 67, 133, if compact { 110 } else { 122 });
        for (i, row) in lines[..count.min(3)].iter().enumerate() {
            if !center(
                font,
                frame,
                row.text(&text[2]),
                (if compact { 117 } else { 129 }) + i as i32 * 18,
                16,
                16,
            ) {
                return false;
            }
        }
    } else {
        let start = 3 + (position.local - 1) as usize * 5;
        for (i, row) in lines[start..count.min(start + 5)].iter().enumerate() {
            if !center(font, frame, row.text(&text[2]), 43 + i as i32 * 24, 16, 16) {
                return false;
            }
        }
    }
    true
}
