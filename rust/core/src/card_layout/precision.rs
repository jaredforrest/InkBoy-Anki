use super::{Font, Frame, Text, center, header, line, quantity, raw_field, value};

fn precision_attribute(out: &mut Text, tag: &[u8], prefix: &[u8]) -> bool {
    let Some(start) = tag
        .windows(prefix.len())
        .position(|w| w == prefix)
        .map(|p| p + prefix.len())
    else {
        return false;
    };
    let Some(end) = tag[start..].iter().position(|&b| b == b'"') else {
        return false;
    };
    end != 0 && out.clean(&tag[start..start + end])
}
fn precision_label(font: &mut Font, frame: &mut Frame, label: &[u8], y: i32) -> bool {
    let mut text = [0u32; 16];
    if label.len() > 16 {
        return false;
    }
    for (i, &b) in label.iter().enumerate() {
        text[i] = b as u32;
    }
    center(font, frame, &text[..label.len()], y - 9, 10, 10)
}
pub(super) fn precision_card(
    font: &mut Font,
    frame: &mut Frame,
    text: &mut [Text; 4],
    fields: &[u8],
    result: u32,
    answer: bool,
) -> bool {
    let Some(back) = raw_field(fields, result) else {
        return false;
    };
    if !back.starts_with(b"<span ") {
        return false;
    }
    let Some(end) = back.iter().position(|&b| b == b'>') else {
        return false;
    };
    let tag = &back[..end];
    if !precision_attribute(&mut text[3], tag, b"data-precision=\"")
        && !precision_attribute(&mut text[3], tag, b"data-uc=\"")
    {
        return false;
    }
    let exact = text[3].len == 5 && text[3].text[0] == 69;
    let mut category = [0; 25];
    if text[0].len >= category.len() {
        return false;
    }
    for (i, &cp) in value(&text[0]).iter().enumerate() {
        if cp > 127 {
            return false;
        }
        category[i] = (cp as u8).to_ascii_uppercase();
    }
    if !header(font, frame, &category[..text[0].len]) {
        return false;
    }
    if !answer {
        if !quantity(font, frame, &text[1], 75, 32, 16, 28) {
            return false;
        }
        line(frame, 83, 117, 114);
        return precision_label(font, frame, b"TO", 127)
            && quantity(font, frame, &text[2], 152, 24, 12, 0);
    }
    precision_answer(font, frame, text, tag, exact)
}

fn precision_answer(
    font: &mut Font,
    frame: &mut Frame,
    text: &mut [Text; 4],
    tag: &[u8],
    exact: bool,
) -> bool {
    let ref_exact = precision_attribute(&mut text[3], tag, b"data-label=\"")
        && text[3].len == 5
        && text[3].text[0] == 69;
    let reference = precision_attribute(&mut text[3], tag, b"data-ref=\"");
    if !precision_label(
        font,
        frame,
        if exact { b"EXACT" } else { b"ROUNDED" },
        if reference { 44 } else { 57 },
    ) || !quantity(
        font,
        frame,
        &text[2],
        if reference { 80 } else { 99 },
        32,
        16,
        if reference { 24 } else { 28 },
    ) {
        return false;
    }
    if !reference {
        return true;
    }
    line(frame, 82, 118, 111);
    precision_label(
        font,
        frame,
        if ref_exact { b"EXACT" } else { b"MORE DIGITS" },
        124,
    ) && quantity(font, frame, &text[3], 152, 18, 12, 16)
}
