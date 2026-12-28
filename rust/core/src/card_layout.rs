//! The native 200x200 card renderer, shared by all Anki decks.
use crate::{
    card_sections::{self, Kind, Section},
    card_text::{Text, fraction},
    font::{BODY_BYTES, Font, Surface as Frame},
};
use core::{
    ffi::{CStr, c_char, c_void},
    fmt::{self, Write},
    ptr,
};

const SIZES: [u32; 12] = [10, 12, 14, 16, 18, 20, 24, 28, 32, 40, 48, 64];
const FRAME_BYTES: usize = 5000;
const MAX_LINES: usize = 128;
const NONE: u32 = u32::MAX;
type Binary = [u8; FRAME_BYTES];
#[derive(Clone, Copy, Default)]
struct Line {
    start: usize,
    length: usize,
}
impl Line {
    fn text(self, text: &Text) -> &[u32] {
        &text.text[self.start..self.start + self.length]
    }
}
fn value(text: &Text) -> &[u32] {
    &text.text[..text.len]
}

unsafe extern "C" {
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
}
struct Scratch(*mut Text);
impl Scratch {
    fn new(count: usize) -> Option<Self> {
        let raw: *mut Text = unsafe { calloc(count, core::mem::size_of::<Text>()) }.cast();
        if raw.is_null() { None } else { Some(Self(raw)) }
    }
    fn one(&mut self) -> &mut Text {
        unsafe { &mut *self.0 }
    }
    fn four(&mut self) -> &mut [Text; 4] {
        unsafe { &mut *self.0.cast() }
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        unsafe { free(self.0.cast()) };
    }
}

fn raw_field(fields: &[u8], ordinal: u32) -> Option<&[u8]> {
    fields.split(|&b| b == 31).nth(ordinal as usize)
}
fn field(out: &mut Text, fields: &[u8], ordinal: u32) -> bool {
    if ordinal == NONE {
        out.len = 0;
        return true;
    }
    match raw_field(fields, ordinal) {
        Some(raw) => out.clean(raw),
        None => {
            out.len = 0;
            true
        }
    }
}
fn center(
    font: &mut Font,
    frame: &mut Frame,
    text: &[u32],
    y: i32,
    preferred: u32,
    minimum: u32,
) -> bool {
    for size in SIZES
        .into_iter()
        .rev()
        .filter(|s| *s <= preferred && *s >= minimum)
    {
        if !font.open(size) {
            return false;
        }
        let width = font.width(text);
        if width <= 184 {
            return font.draw(frame, (200 - width as i32) / 2, y, text);
        }
    }
    false
}
fn plain(
    font: &mut Font,
    frame: &mut Frame,
    raw: &[u8],
    x: i32,
    y: i32,
    size: u32,
    right: bool,
) -> bool {
    let Some(mut scratch) = Scratch::new(1) else {
        return false;
    };
    let text = scratch.one();
    if !text.clean(raw) || !font.open(size) {
        return false;
    }
    let width = font.width(value(text));
    width <= 184
        && font.draw(
            frame,
            if right { x - width as i32 } else { x },
            y,
            value(text),
        )
}
fn line(frame: &mut Frame, start: u32, end: u32, y: u32) {
    if y >= 176 || end >= 200 {
        return;
    }
    for x in start..=end {
        frame.ink(x as usize, y as usize, 3);
    }
}
fn header(font: &mut Font, frame: &mut Frame, title: &[u8]) -> bool {
    frame.clear();
    for y in 8..=20 {
        line(frame, 8, 11, y);
    }
    line(frame, 8, 192, 28);
    plain(font, frame, b"ANKI", 17, 7, 10, false) && plain(font, frame, title, 192, 7, 10, true)
}
fn wrap(font: &mut Font, text: &Text, size: u32, lines: &mut [Line]) -> usize {
    if !font.open(size) {
        return 0;
    }
    let (mut start, mut count) = (0, 0);
    while start < text.len && count < lines.len() {
        let (mut end, mut space) = (start, start);
        while end < text.len {
            if font.width(&text.text[start..=end]) > 184 {
                break;
            }
            if text.text[end] == 32 {
                space = end;
            }
            end += 1;
        }
        if end == start {
            end += 1;
        } else if end < text.len && space > start {
            end = space;
        }
        lines[count] = Line {
            start,
            length: end - start,
        };
        count += 1;
        start = end;
        while start < text.len && text.text[start] == 32 {
            start += 1;
        }
    }
    if start == text.len { count } else { 0 }
}
fn block(
    font: &mut Font,
    frame: &mut Frame,
    text: &Text,
    y: i32,
    size: u32,
    max_lines: usize,
) -> bool {
    let mut lines = [Line::default(); MAX_LINES];
    let count = wrap(font, text, size, &mut lines);
    if (count == 0 && text.len != 0) || count > max_lines {
        return false;
    }
    lines[..count].iter().enumerate().all(|(i, row)| {
        center(
            font,
            frame,
            row.text(text),
            y + i as i32 * (size + 5) as i32,
            size,
            size,
        )
    })
}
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
fn stacked_quantity(
    font: &mut Font,
    frame: &mut Frame,
    text: &Text,
    y: i32,
    high: u32,
    low: u32,
) -> bool {
    let text = value(text);
    if fraction(text, 0).is_none() {
        return false;
    }
    for size in SIZES.into_iter().rev().filter(|s| *s <= high && *s >= low) {
        let small = SIZES
            .into_iter()
            .rfind(|s| *s <= size * 2 / 3)
            .unwrap_or(10);
        let middle = y - size as i32 / 3;
        if middle - small as i32 - 3 < 30 || middle + small as i32 + 5 >= 176 {
            continue;
        }
        let (mut width, mut pos) = (0, 0);
        while let Some(f) = fraction(text, pos) {
            if !font.open(size) {
                return false;
            }
            width += font.width(&text[pos..f.start]);
            if !font.open(small) {
                return false;
            }
            let a = font.width(&text[f.start..f.slash]);
            let b = font.width(&text[f.slash + 1..f.end]);
            width += a.max(b) + 4;
            pos = f.end;
        }
        if !font.open(size) {
            return false;
        }
        width += font.width(&text[pos..]);
        if width > 182 {
            continue;
        }
        let mut x = (200 - width as i32) / 2;
        let top = y - ((size * 4 + 2) / 5) as i32;
        pos = 0;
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
fn quantity(
    font: &mut Font,
    frame: &mut Frame,
    text: &Text,
    y: i32,
    high: u32,
    low: u32,
    max_double: u32,
) -> bool {
    if stacked_quantity(font, frame, text, y, high, low) {
        return true;
    }
    let text = value(text);
    for size in SIZES.into_iter().rev().filter(|s| *s <= high && *s >= low) {
        if !font.open(size) {
            return false;
        }
        let full = font.width(text);
        let top = y - ((size * 4 + 2) / 5) as i32;
        if full <= 182 {
            return center(font, frame, text, top, size, size);
        }
        if size > max_double || (size > low && full * (size - 2) <= 180 * size) {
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
            return center(font, frame, &text[..cut], top - offset, size, size)
                && center(font, frame, &text[cut + 1..], top + offset, size, size);
        }
    }
    false
}
fn precision_card(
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
#[derive(Clone, Copy, Default)]
struct Side {
    order: [u32; 32],
    joined: [bool; 32],
    count: usize,
}
fn parse_side(raw: &[u8], field_count: u32, index: u32) -> Option<Side> {
    let mut side = Side::default();
    let mut pos = 0;
    loop {
        if side.count == 32 {
            return None;
        }
        let start = pos;
        let mut value = 0;
        while pos < raw.len() && raw[pos].is_ascii_digit() {
            value = value * 10 + u32::from(raw[pos] - b'0');
            if value >= 32 {
                return None;
            }
            pos += 1;
        }
        if start == pos || value >= field_count || value == index {
            return None;
        }
        side.order[side.count] = value;
        side.joined[side.count] = raw.get(pos) == Some(&b'+');
        side.count += 1;
        if pos == raw.len() {
            break;
        }
        if !matches!(raw[pos], b'+' | b',') {
            return None;
        }
        pos += 1;
    }
    Some(side)
}
fn metadata<'a>(fields: &'a [u8], explicit: Option<&'a [u8]>) -> Option<(&'a [u8], u32)> {
    let (raw, index) = if let Some(raw) = explicit.filter(|s| !s.is_empty()) {
        (raw, NONE)
    } else {
        let (index, raw) = fields
            .split(|&b| b == 31)
            .take(32)
            .enumerate()
            .find(|(_, raw)| raw.starts_with(b"inkboy:v1:") || raw.starts_with(b"inkboy:v2:"))?;
        (raw, index as u32)
    };
    let raw:&[u8]=match raw{
        b"inkboy:v1:quantity"=>b"inkboy:v2:front=compare(0,1,4,2);back=precision(0,1,2)",
        b"inkboy:v1:language"=>b"inkboy:v2:front=hero(0,MANDARIN,SAY IT / DEFINE IT);back=detail(0,2,18,3,4,0,MEANING)|context(5,7,8,6,5,EXAMPLE,PRONUNCIATION,TRANSLATION,IN CONTEXT)",
        _=>raw,
    };
    Some((raw, index))
}
fn sides(raw: &[u8], version: u8) -> Option<(&[u8], &[u8])> {
    let prefix = if version == 2 {
        b"inkboy:v2:front="
    } else {
        b"inkboy:v1:front="
    };
    let front = raw.strip_prefix(prefix)?;
    let split = front.iter().position(|&b| b == b';')?;
    let back = front[split..].strip_prefix(b";back=")?;
    let front = &front[..split];
    if front.is_empty() || back.is_empty() {
        None
    } else {
        Some((front, back))
    }
}
fn field_count(fields: &[u8]) -> u32 {
    1 + fields.iter().filter(|&&b| b == 31).count() as u32
}
fn validate(raw: &[u8], fields: &[u8], index: u32) -> bool {
    let count = field_count(fields);
    if raw.starts_with(b"inkboy:v2:") {
        let Some((front, back)) = sides(raw, 2) else {
            return false;
        };
        for mut side in [front, back] {
            let mut sections = 0;
            while !side.is_empty() {
                sections += 1;
                if sections > 32 {
                    return false;
                }
                let Some((_, used)) = card_sections::parse(side, count, index) else {
                    return false;
                };
                side = &side[used..];
            }
        }
        true
    } else {
        sides(raw, 1).is_some_and(|(front, back)| {
            parse_side(front, count, index).is_some() && parse_side(back, count, index).is_some()
        })
    }
}
fn grouped_height(
    font: &mut Font,
    fields: &[u8],
    order: &[u32],
    text: &mut Text,
    mut frame: Option<&mut Frame>,
    y: i32,
) -> u32 {
    let (mut height, mut shown) = (0, 0);
    for &ordinal in order {
        if !field(text, fields, ordinal) {
            return 0;
        }
        if text.len == 0 {
            continue;
        }
        let size = if shown == 0 {
            28
        } else if shown == 1 {
            18
        } else {
            14
        };
        let mut lines = [Line::default(); MAX_LINES];
        let rows = wrap(font, text, size, &mut lines);
        if rows == 0 {
            return 0;
        }
        if shown != 0 {
            height += 7;
        }
        let stride = size + 4;
        if height + rows as u32 * stride > 136 {
            return 0;
        }
        if let Some(frame) = frame.as_deref_mut() {
            for (row, line) in lines[..rows].iter().enumerate() {
                if !center(
                    font,
                    frame,
                    line.text(text),
                    y + height as i32 + row as i32 * stride as i32,
                    size,
                    size,
                ) {
                    return 0;
                }
            }
        }
        height += rows as u32 * stride;
        shown += 1;
    }
    height
}
fn generic(
    font: &mut Font,
    mut frame: Option<&mut Frame>,
    fields: &[u8],
    side: &Side,
    answer: bool,
    page: u32,
    pages: &mut u32,
    text: &mut Text,
) -> bool {
    let (mut total, mut drawn, mut i) = (0, false, 0);
    let title = if answer {
        b"ANSWER".as_slice()
    } else {
        b"QUESTION"
    };
    while i < side.count {
        let mut last = i;
        while last + 1 < side.count && side.joined[last] {
            last += 1;
        }
        if last > i {
            let height = grouped_height(font, fields, &side.order[i..=last], text, None, 0);
            if height != 0 {
                if page == total {
                    let Some(frame) = frame.as_deref_mut() else {
                        return false;
                    };
                    if !header(font, frame, title)
                        || grouped_height(
                            font,
                            fields,
                            &side.order[i..=last],
                            text,
                            Some(frame),
                            34 + (140 - height as i32) / 2,
                        ) == 0
                    {
                        return false;
                    }
                    drawn = true;
                }
                total += 1;
                i = last + 1;
                continue;
            }
        }
        if !field(text, fields, side.order[i]) {
            return false;
        }
        i += 1;
        if text.len == 0 {
            continue;
        }
        let mut lines = [Line::default(); MAX_LINES];
        let count = wrap(font, text, 18, &mut lines);
        if count == 0 {
            return false;
        }
        let section_pages = count.div_ceil(6) as u32;
        if page >= total && page - total < section_pages {
            let Some(frame) = frame.as_deref_mut() else {
                return false;
            };
            if !header(font, frame, title) {
                return false;
            }
            if count == 1
                && (stacked_quantity(font, frame, text, 110, 40, 18)
                    || center(font, frame, value(text), 65, 40, 18))
            {
                drawn = true;
            } else {
                let first = (page - total) as usize * 6;
                let rows = (count - first).min(6);
                let y = 39 + (6 - rows) as i32 * 11;
                for (row, line) in lines[first..first + rows].iter().enumerate() {
                    if !center(font, frame, line.text(text), y + row as i32 * 22, 18, 18) {
                        return false;
                    }
                }
                drawn = true;
            }
        }
        total += section_pages;
    }
    *pages = total;
    drawn || page == NONE
}
fn render_quantity(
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
    if result != NONE && precision_card(font, frame, text, fields, result, answer) {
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
    if answer {
        if !stacked_quantity(font, frame, &text[2], 99, 32, 18)
            && !center(font, frame, value(&text[2]), 69, 32, 18)
            && !block(font, frame, &text[2], 55, 20, 2)
        {
            return false;
        }
        line(frame, 82, 118, 119);
        return center(font, frame, value(&text[1]), 134, 16, 10);
    }
    if !stacked_quantity(font, frame, &text[1], 97, 32, 18)
        && !center(font, frame, value(&text[1]), 67, 32, 20)
        && !block(font, frame, &text[1], 52, 20, 2)
        && !block(font, frame, &text[1], 43, 16, 3)
    {
        return false;
    }
    line(frame, 82, 118, 116);
    plain(font, frame, b"TO", 94, 124, 10, false)
        && center(font, frame, value(&text[2]), 143, 20, 12)
}
fn detail_lines(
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
fn label(section: &Section, index: usize) -> &[u8] {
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
fn heading(font: &mut Font, frame: &mut Frame, label: &[u8], page: u32, total: u32) -> bool {
    let mut heading = Heading {
        bytes: [0; 64],
        len: 0,
    };
    let Ok(label) = core::str::from_utf8(label) else {
        return false;
    };
    if write!(&mut heading, "{} {}/{}", label, page + 1, total).is_err() {
        return false;
    }
    header(font, frame, &heading.bytes[..heading.len])
}
fn render_detail(
    font: &mut Font,
    frame: &mut Frame,
    text: &mut [Text; 4],
    fields: &[u8],
    section: &Section,
    page: u32,
    global: u32,
    total: u32,
) -> bool {
    let mut lines = [Line::default(); MAX_LINES];
    let Some(count) = detail_lines(font, fields, section, text, &mut lines) else {
        return false;
    };
    if !heading(font, frame, label(section, 0), global, total) {
        return false;
    }
    if page == 0 {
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
        let start = 3 + (page - 1) as usize * 5;
        for (i, row) in lines[start..count.min(start + 5)].iter().enumerate() {
            if !center(font, frame, row.text(&text[2]), 43 + i as i32 * 24, 16, 16) {
                return false;
            }
        }
    }
    true
}
const CONTEXT_SIZES: [u32; 3] = [24, 14, 12];
const CONTEXT_ROWS: [usize; 3] = [4, 6, 6];
fn context_lines(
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
fn context_pages(counts: [usize; 3]) -> (u32, [u32; 3], bool) {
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
fn render_context(
    font: &mut Font,
    frame: &mut Frame,
    text: &mut [Text; 4],
    fields: &[u8],
    section: &Section,
    mut page: u32,
    global: u32,
    total: u32,
) -> bool {
    let Some(counts) = context_lines(font, fields, section, text) else {
        return false;
    };
    let (count, pages, separate) = context_pages(counts);
    if count == 0 {
        return false;
    }
    if separate {
        let mut group = 0;
        while group < 2 && page >= pages[group] {
            page -= pages[group];
            group += 1;
        }
        let size = CONTEXT_SIZES[group];
        let rows = CONTEXT_ROWS[group];
        let mut lines = [Line::default(); MAX_LINES];
        let count = wrap(font, &text[group], size, &mut lines);
        if count == 0 || !heading(font, frame, label(section, group), global, total) {
            return false;
        }
        let start = page as usize * rows;
        for (i, row) in lines[start..count.min(start + rows)].iter().enumerate() {
            if !center(
                font,
                frame,
                row.text(&text[group]),
                39 + i as i32 * (size + 7) as i32,
                size,
                size,
            ) {
                return false;
            }
        }
        true
    } else {
        heading(font, frame, label(section, 3), global, total)
            && (block(font, frame, &text[0], 39, 24, 2) || block(font, frame, &text[0], 39, 18, 2))
            && block(font, frame, &text[1], 106, 14, 2)
            && block(font, frame, &text[2], 146, 12, 2)
    }
}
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
fn sections(
    font: &mut Font,
    frame: &mut Frame,
    text: &mut [Text; 4],
    fields: &[u8],
    mut side: &[u8],
    index: u32,
    answer: bool,
    page: u32,
    pages: &mut u32,
    sound: &mut u32,
    source: &mut u32,
) -> bool {
    let (mut total, mut selected) = (0, None);
    let count = field_count(fields);
    while !side.is_empty() {
        let Some((section, used)) = card_sections::parse(side, count, index) else {
            return false;
        };
        side = &side[used..];
        let Some(pages) = measure(font, text, fields, &section, answer) else {
            return false;
        };
        if page >= total && page - total < pages {
            selected = Some((section, page - total));
        }
        total += pages;
    }
    *pages = total;
    let Some((section, local)) = selected else {
        return false;
    };
    match section.kind {
        Kind::Compare | Kind::Precision => render_quantity(font, frame, text, fields, &section),
        Kind::Hero => {
            if !field(&mut text[0], fields, section.fields[0])
                || text[0].len == 0
                || !header(font, frame, label(&section, 0))
                || !center(font, frame, value(&text[0]), 52, 64, 28)
            {
                return false;
            }
            line(frame, 79, 121, 137);
            text[1].clean(label(&section, 1)) && center(font, frame, value(&text[1]), 148, 12, 10)
        }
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
unsafe fn cbytes<'a>(raw: *const c_char) -> Option<&'a [u8]> {
    if raw.is_null() {
        None
    } else {
        Some(unsafe { CStr::from_ptr(raw) }.to_bytes())
    }
}
/// # Safety
/// Strings must be valid C strings or optional null metadata.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_card_supported_layout(
    _deck: *const c_char,
    fields: *const c_char,
    explicit: *const c_char,
) -> bool {
    let Some(fields) = (unsafe { cbytes(fields) }) else {
        return false;
    };
    metadata(fields, unsafe { cbytes(explicit) })
        .is_some_and(|(raw, index)| validate(raw, fields, index))
}
/// # Safety
/// Strings must be valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_card_supported(deck: *const c_char, fields: *const c_char) -> bool {
    unsafe { inkboy_card_supported_layout(deck, fields, ptr::null()) }
}
/// # Safety
/// Strings must be valid C strings. Output pointers must be writable, and
/// frame must provide 5000 writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_render_card_with_media(
    directory: *const c_char,
    _deck: *const c_char,
    fields: *const c_char,
    explicit: *const c_char,
    answer: bool,
    page: u32,
    pages: *mut u32,
    audio: *mut u32,
    audio_source: *mut u32,
    frame: *mut Binary,
) -> bool {
    unsafe {
        render_card_shaded(
            directory,
            _deck,
            fields,
            explicit,
            answer,
            page,
            pages,
            audio,
            audio_source,
            frame,
            None,
        )
    }
}

/// # Safety
/// Same pointer contract as inkboy_render_card_with_media. The optional
/// shade buffer must be distinct from all inputs and outputs.
pub unsafe fn render_card_shaded(
    directory: *const c_char,
    _deck: *const c_char,
    fields: *const c_char,
    explicit: *const c_char,
    answer: bool,
    page: u32,
    pages: *mut u32,
    audio: *mut u32,
    audio_source: *mut u32,
    frame: *mut Binary,
    shades: Option<&mut [u8; BODY_BYTES]>,
) -> bool {
    let (mut sound, mut source) = (NONE, NONE);
    if !audio.is_null() {
        unsafe {
            audio.write(NONE);
        }
    }
    if !audio_source.is_null() {
        unsafe {
            audio_source.write(NONE);
        }
    }
    if directory.is_null() || pages.is_null() || frame.is_null() {
        return false;
    }
    let Some(fields) = (unsafe { cbytes(fields) }) else {
        return false;
    };
    let Some((raw, index)) = metadata(fields, unsafe { cbytes(explicit) }) else {
        return false;
    };
    if !validate(raw, fields, index) {
        return false;
    }
    let mut font = Font::new(directory);
    let Some(mut scratch) = Scratch::new(4) else {
        return false;
    };
    let text = scratch.four();
    // The caller may supply an uninitialized frame. Initialize before borrowing.
    unsafe {
        ptr::write_bytes(frame, 0, 1);
    }
    let frame = &mut Frame {
        mono: unsafe { &mut *frame },
        shades,
    };
    let mut total = 0;
    let ok = if raw.starts_with(b"inkboy:v2:") {
        let (front, back) = sides(raw, 2).unwrap();
        sections(
            &mut font,
            frame,
            text,
            fields,
            if answer { back } else { front },
            index,
            answer,
            page,
            &mut total,
            &mut sound,
            &mut source,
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
            &mut font,
            Some(frame),
            fields,
            &side,
            answer,
            page,
            &mut total,
            &mut text[0],
        )
    };
    font.close();
    unsafe {
        pages.write(total);
    }
    if !audio.is_null() {
        unsafe {
            audio.write(sound);
        }
    }
    if !audio_source.is_null() {
        unsafe {
            audio_source.write(source);
        }
    }
    ok
}
/// # Safety
/// Same contract as inkboy_render_card_with_media.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_render_card_from_template(
    dir: *const c_char,
    deck: *const c_char,
    fields: *const c_char,
    metadata: *const c_char,
    answer: bool,
    page: u32,
    pages: *mut u32,
    audio: *mut u32,
    frame: *mut Binary,
) -> bool {
    unsafe {
        inkboy_render_card_with_media(
            dir,
            deck,
            fields,
            metadata,
            answer,
            page,
            pages,
            audio,
            ptr::null_mut(),
            frame,
        )
    }
}
/// # Safety
/// Same contract as inkboy_render_card_with_media, with implicit metadata.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_render_card_with_audio(
    dir: *const c_char,
    deck: *const c_char,
    fields: *const c_char,
    answer: bool,
    page: u32,
    pages: *mut u32,
    audio: *mut u32,
    frame: *mut Binary,
) -> bool {
    unsafe {
        inkboy_render_card_from_template(
            dir,
            deck,
            fields,
            ptr::null(),
            answer,
            page,
            pages,
            audio,
            frame,
        )
    }
}
/// # Safety
/// Same contract as inkboy_render_card_with_media, with implicit metadata.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_render_card(
    dir: *const c_char,
    deck: *const c_char,
    fields: *const c_char,
    answer: bool,
    page: u32,
    pages: *mut u32,
    frame: *mut Binary,
) -> bool {
    unsafe {
        inkboy_render_card_with_audio(
            dir,
            deck,
            fields,
            answer,
            page,
            pages,
            ptr::null_mut(),
            frame,
        )
    }
}
