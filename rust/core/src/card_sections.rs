//! Parse the native component layout grammar shared by all decks.
use core::{ffi::c_char, slice};

#[repr(C)]
#[derive(Clone, Copy)]
pub enum Kind {
    Text,
    Compare,
    Precision,
    Hero,
    Detail,
    Context,
    Voice,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Section {
    pub(crate) kind: Kind,
    pub(crate) fields: [u32; 6],
    pub(crate) count: u32,
    pub(crate) labels: [[u8; 48]; 4],
}

fn signature(name: &[u8]) -> Option<(Kind, usize, usize)> {
    Some(match name {
        b"text" => (Kind::Text, 0, 0),
        b"compare" => (Kind::Compare, 4, 0),
        b"precision" => (Kind::Precision, 3, 0),
        b"hero" => (Kind::Hero, 1, 2),
        b"detail" => (Kind::Detail, 6, 1),
        b"context" => (Kind::Context, 5, 4),
        b"voice" => (Kind::Voice, 3, 0),
        _ => return None,
    })
}

fn parse_field(argument: &[u8], fields_count: u32, metadata_index: u32) -> Option<u32> {
    if argument == b"-" {
        return Some(u32::MAX);
    }
    let mut value = 0;
    for &digit in argument {
        if !digit.is_ascii_digit() {
            return None;
        }
        value = value * 10 + u32::from(digit - b'0');
        if value >= 32 {
            return None;
        }
    }
    if value >= fields_count || value == metadata_index {
        return None;
    }
    Some(value)
}

fn next_section(input: &[u8], mut pos: usize) -> Option<usize> {
    if pos < input.len() {
        if input[pos] != b'|' || pos + 1 == input.len() {
            return None;
        }
        pos += 1;
    }
    Some(pos)
}

pub(crate) fn parse(
    input: &[u8],
    fields_count: u32,
    metadata_index: u32,
) -> Option<(Section, usize)> {
    let open = input.iter().position(|&b| b == b'(')?;
    let (kind, required, labels) = signature(&input[..open])?;
    let mut section = Section {
        kind,
        fields: [0; 6],
        count: 0,
        labels: [[0; 48]; 4],
    };
    let mut pos = open + 1;
    let mut arguments = 0;
    loop {
        let end = pos
            + input[pos..]
                .iter()
                .position(|&b| matches!(b, b',' | b')'))?;
        if pos == end {
            return None;
        }
        let argument = &input[pos..end];
        if matches!(kind, Kind::Text) || arguments < required {
            if section.count == 6 {
                return None;
            }
            let value = parse_field(argument, fields_count, metadata_index)?;
            section.fields[section.count as usize] = value;
            section.count += 1;
        } else {
            let label = arguments - required;
            if label >= labels || argument.len() >= 48 {
                return None;
            }
            section.labels[label][..argument.len()].copy_from_slice(argument);
        }
        arguments += 1;
        pos = end + 1;
        if input[end] == b')' {
            break;
        }
    }
    if if matches!(kind, Kind::Text) {
        section.count == 0
    } else {
        arguments != required + labels
    } {
        return None;
    }
    Some((section, next_section(input, pos)?))
}

/// # Safety
/// Cursor is an initialized writable slot. Its value and end must delimit
/// a readable range in one allocation. The section output is separately writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_parse_section(
    cursor: *mut *const c_char,
    end: *const c_char,
    section: *mut Section,
    fields_count: u32,
    metadata_index: u32,
) -> bool {
    if cursor.is_null() || section.is_null() {
        return false;
    }
    // SAFETY: the checked cursor slot contains the caller’s current input pointer.
    let start = unsafe { *cursor };
    if start.is_null() || end.is_null() {
        return false;
    }
    // SAFETY: both pointers lie within or one past the same input allocation.
    let length = unsafe { end.offset_from(start) };
    if length <= 0 {
        return false;
    }
    // SAFETY: the positive byte distance is precisely the readable prefix before end.
    let input = unsafe { slice::from_raw_parts(start.cast::<u8>(), length as usize) };
    let Some((parsed, used)) = parse(input, fields_count, metadata_index) else {
        return false;
    };
    // SAFETY: parse returns owned data and consumes at most the supplied slice including the optional separator.
    unsafe {
        section.write(parsed);
        cursor.write(start.add(used));
    }
    true
}
