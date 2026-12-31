use super::{NONE, card_sections};

#[derive(Clone, Copy, Default)]
pub(super) struct Side {
    pub(super) order: [u32; 32],
    pub(super) joined: [bool; 32],
    pub(super) count: usize,
}
pub(super) fn parse_side(raw: &[u8], field_count: u32, index: u32) -> Option<Side> {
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
pub(super) fn metadata<'a>(
    fields: &'a [u8],
    explicit: Option<&'a [u8]>,
) -> Option<(&'a [u8], u32)> {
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
        b"inkboy:v1:language" => b"inkboy:v2:front=hero(0,MANDARIN,SAY IT / DEFINE IT);back=detail(0,2,18,3,4,\
            0,MEANING)|context(5,7,8,6,5,EXAMPLE,PRONUNCIATION,TRANSLATION,IN CONTEXT)",
        _=>raw,
    };
    Some((raw, index))
}
pub(super) fn sides(raw: &[u8], version: u8) -> Option<(&[u8], &[u8])> {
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
pub(super) fn field_count(fields: &[u8]) -> u32 {
    1 + fields.iter().filter(|&&b| b == 31).count() as u32
}
pub(super) fn validate(raw: &[u8], fields: &[u8], index: u32) -> bool {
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
