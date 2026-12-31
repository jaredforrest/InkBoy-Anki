use super::{Font, Frame, SIZES, Text, center, fraction, line, value};
use core::ops::RangeInclusive;

fn measure_width(font: &mut Font, text: &[u32], size: u32, small: u32) -> Option<u32> {
    let (mut width, mut pos) = (0, 0);
    while let Some(f) = fraction(text, pos) {
        if !font.open(size) {
            return None;
        }
        width += font.width(&text[pos..f.start]);
        if !font.open(small) {
            return None;
        }
        let a = font.width(&text[f.start..f.slash]);
        let b = font.width(&text[f.slash + 1..f.end]);
        width += a.max(b) + 4;
        pos = f.end;
    }
    if !font.open(size) {
        return None;
    }
    width += font.width(&text[pos..]);
    Some(width)
}

fn fraction_geometry(size: u32, y: i32) -> (u32, i32) {
    let small = SIZES
        .into_iter()
        .rfind(|s| *s <= size * 2 / 3)
        .unwrap_or(10);
    let middle = y - size as i32 / 3;
    (small, middle)
}

pub(super) fn stacked_quantity(
    font: &mut Font,
    frame: &mut Frame,
    text: &Text,
    y: i32,
    sizes: RangeInclusive<u32>,
) -> bool {
    let text = value(text);
    if fraction(text, 0).is_none() {
        return false;
    }
    for size in SIZES.into_iter().rev().filter(|s| sizes.contains(s)) {
        let (small, middle) = fraction_geometry(size, y);
        if middle - small as i32 - 3 < 30 || middle + small as i32 + 5 >= 176 {
            continue;
        }
        let Some(width) = measure_width(font, text, size, small) else {
            return false;
        };
        if width > 182 {
            continue;
        }
        let mut x = (200 - width as i32) / 2;
        let top = y - ((size * 4 + 2) / 5) as i32;
        let mut pos = 0;
        while let Some(f) = fraction(text, pos) {
            if !font.open(size) || !font.draw(frame, x, top, &text[pos..f.start]) {
                return false;
            }
            x += font.width(&text[pos..f.start]) as i32;
            if !font.open(small) {
                return false;
            }
            let a = font.width(&text[f.start..f.slash]);
            let b = font.width(&text[f.slash + 1..f.end]);
            let width = a.max(b) + 4;
            if !font.draw(
                frame,
                x + (width - a) as i32 / 2,
                middle - small as i32 - 3,
                &text[f.start..f.slash],
            ) || !font.draw(
                frame,
                x + (width - b) as i32 / 2,
                middle + 1,
                &text[f.slash + 1..f.end],
            ) {
                return false;
            }
            line(frame, x as u32, x as u32 + width - 1, middle as u32);
            x += width as i32;
            pos = f.end;
        }
        return font.open(size) && font.draw(frame, x, top, &text[pos..]);
    }
    false
}
pub(super) struct QuantitySizes {
    single: RangeInclusive<u32>,
    double: u32,
}
impl QuantitySizes {
    pub(super) fn new(single: RangeInclusive<u32>, double: u32) -> Self {
        Self { single, double }
    }
}
pub(super) fn quantity(
    font: &mut Font,
    frame: &mut Frame,
    text: &Text,
    y: i32,
    QuantitySizes {
        single: sizes,
        double: max_double,
    }: QuantitySizes,
) -> bool {
    if stacked_quantity(font, frame, text, y, sizes.clone()) {
        return true;
    }
    let text = value(text);
    for size in SIZES.into_iter().rev().filter(|s| sizes.contains(s)) {
        if !font.open(size) {
            return false;
        }
        let full = font.width(text);
        let top = y - ((size * 4 + 2) / 5) as i32;
        if full <= 182 {
            return center(font, frame, text, top, size..=size);
        }
        if size > max_double || (size > *sizes.start() && full * (size - 2) <= 180 * size) {
            continue;
        }
        let (mut cut, mut best) = (0, 183);
        for i in 1..text.len().saturating_sub(1) {
            if text[i] != 32
                || !(97..=122).contains(&text[i - 1])
                || !(48..=57).contains(&text[i + 1])
            {
                continue;
            }
            let width = font.width(&text[..i]).max(font.width(&text[i + 1..]));
            if width < best {
                cut = i;
                best = width;
            }
        }
        if cut != 0 {
            let offset = size as i32 / 2 + 2;
            return center(font, frame, &text[..cut], top - offset, size..=size)
                && center(font, frame, &text[cut + 1..], top + offset, size..=size);
        }
    }
    false
}
