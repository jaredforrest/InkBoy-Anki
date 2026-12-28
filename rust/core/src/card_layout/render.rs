use super::*;

pub(super) fn render_side(
    font: &mut Font,
    frame: &mut Frame,
    text: &mut [Text; 4],
    fields: &[u8],
    raw: &[u8],
    index: u32,
    answer: bool,
    page: u32,
    total: &mut u32,
    sound: &mut u32,
    source: &mut u32,
) -> bool {
    if raw.starts_with(b"inkboy:v2:") {
        let (front, back) = sides(raw, 2).unwrap();
        sections(
            font,
            frame,
            text,
            fields,
            if answer { back } else { front },
            index,
            answer,
            page,
            total,
            sound,
            source,
        )
    } else {
        let (front, back) = sides(raw, 1).unwrap();
        let side = parse_side(
            if answer { back } else { front },
            field_count(fields),
            index,
        )
        .unwrap();
        generic(
            font,
            Some(frame),
            fields,
            &side,
            answer,
            page,
            total,
            &mut text[0],
        )
    }
}
