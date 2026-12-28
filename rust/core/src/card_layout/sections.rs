use super::*;

fn text_section(
    font: &mut Font,
    frame: Option<&mut Frame>,
    text: &mut Text,
    fields: &[u8],
    section: &Section,
    answer: bool,
    page: u32,
    pages: &mut u32,
) -> bool {
    let count = if matches!(section.kind, Kind::Voice) {
        1
    } else {
        section.count as usize
    };
    let mut side = Side {
        count,
        ..Side::default()
    };
    for i in 0..count {
        if section.fields[i] == NONE {
            return false;
        }
        side.order[i] = section.fields[i];
        side.joined[i] = i + 1 < count;
    }
    generic(font, frame, fields, &side, answer, page, pages, text)
}
fn measure(
    font: &mut Font,
    text: &mut [Text; 4],
    fields: &[u8],
    section: &Section,
    answer: bool,
) -> Option<u32> {
    match section.kind {
        Kind::Text | Kind::Voice => {
            let mut pages = 0;
            text_section(
                font,
                None,
                &mut text[0],
                fields,
                section,
                answer,
                NONE,
                &mut pages,
            )
            .then_some(pages)
        }
        Kind::Detail => {
            let mut lines = [Line::default(); MAX_LINES];
            let count = detail_lines(font, fields, section, text, &mut lines)?;
            Some(1 + count.saturating_sub(3).div_ceil(5) as u32)
        }
        Kind::Context => Some(context_pages(context_lines(font, fields, section, text)?).0),
        _ => Some(1),
    }
}
fn render_hero(
    font: &mut Font,
    frame: &mut Frame,
    text: &mut [Text; 4],
    fields: &[u8],
    section: &Section,
) -> bool {
    if !field(&mut text[0], fields, section.fields[0])
        || text[0].len == 0
        || !header(font, frame, label(section, 0))
        || !center(font, frame, value(&text[0]), 52, 64, 28)
    {
        return false;
    }
    line(frame, 79, 121, 137);
    text[1].clean(label(section, 1)) && center(font, frame, value(&text[1]), 148, 12, 10)
}

fn select_section(
    font: &mut Font,
    text: &mut [Text; 4],
    fields: &[u8],
    mut side: &[u8],
    index: u32,
    answer: bool,
    page: u32,
    pages: &mut u32,
) -> Option<(Section, u32)> {
    let (mut total, mut selected) = (0, None);
    let count = field_count(fields);
    while !side.is_empty() {
        let Some((section, used)) = card_sections::parse(side, count, index) else {
            return None;
        };
        side = &side[used..];
        let Some(pages) = measure(font, text, fields, &section, answer) else {
            return None;
        };
        if page >= total && page - total < pages {
            selected = Some((section, page - total));
        }
        total += pages;
    }
    *pages = total;
    selected
}

pub(super) fn sections(
    font: &mut Font,
    frame: &mut Frame,
    text: &mut [Text; 4],
    fields: &[u8],
    side: &[u8],
    index: u32,
    answer: bool,
    page: u32,
    pages: &mut u32,
    sound: &mut u32,
    source: &mut u32,
) -> bool {
    let Some((section, local)) =
        select_section(font, text, fields, side, index, answer, page, pages)
    else {
        return false;
    };
    let total = *pages;
    match section.kind {
        Kind::Compare | Kind::Precision => render_quantity(font, frame, text, fields, &section),
        Kind::Hero => render_hero(font, frame, text, fields, &section),
        Kind::Detail => {
            *sound = section.fields[4];
            *source = section.fields[5];
            render_detail(font, frame, text, fields, &section, local, page, total)
        }
        Kind::Context => {
            *sound = section.fields[3];
            *source = section.fields[4];
            render_context(font, frame, text, fields, &section, local, page, total)
        }
        Kind::Text | Kind::Voice => {
            if matches!(section.kind, Kind::Voice) {
                *sound = section.fields[1];
                *source = section.fields[2];
            }
            text_section(
                font,
                Some(frame),
                &mut text[0],
                fields,
                &section,
                answer,
                local,
                &mut 0,
            )
        }
    }
}
