use super::Layout;
use super::drawing::Block;
use super::{
    Font, Frame, Kind, NONE, Section, Text, block, center, field, header, line, plain,
    precision_card, stacked_quantity, value,
};

pub(super) fn render_quantity(
    font: &mut Font,
    frame: &mut Frame,
    text: &mut [Text; 4],
    fields: &[u8],
    section: &Section,
) -> bool {
    let answer = matches!(section.kind, Kind::Precision);
    let result = section.fields[if answer { 2 } else { 3 }];
    for (i, slot) in text[..3].iter_mut().enumerate() {
        if !field(slot, fields, section.fields[i]) {
            return false;
        }
    }
    if text[1].len == 0 || text[2].len == 0 {
        return false;
    }
    if result != NONE && precision_card(Layout { font, fields, text }, frame, result, answer) {
        return true;
    }
    if !header(font, frame, if answer { b"RESULT" } else { b"CONVERT" }) {
        return false;
    }
    let length = text[0].len;
    for cp in &mut text[0].text[..length] {
        if (97..=122).contains(cp) {
            *cp -= 32;
        }
    }
    if !font.draw(frame, 9, 36, value(&text[0])) {
        return false;
    }
    draw_conversion(font, frame, text, answer)
}

fn draw_conversion(font: &mut Font, frame: &mut Frame, text: &[Text; 4], answer: bool) -> bool {
    if answer {
        if !stacked_quantity(font, frame, &text[2], 99, 18..=32)
            && !center(font, frame, value(&text[2]), 69, 18..=32)
            && !block(font, frame, &text[2], 55, Block::new(20, 2))
        {
            return false;
        }
        line(frame, 82, 118, 119);
        return center(font, frame, value(&text[1]), 134, 10..=16);
    }
    if !stacked_quantity(font, frame, &text[1], 97, 18..=32)
        && !center(font, frame, value(&text[1]), 67, 20..=32)
        && !block(font, frame, &text[1], 52, Block::new(20, 2))
        && !block(font, frame, &text[1], 43, Block::new(16, 3))
    {
        return false;
    }
    line(frame, 82, 118, 116);
    plain(font, frame, b"TO", (94, 124), false)
        && center(font, frame, value(&text[2]), 143, 12..=20)
}
