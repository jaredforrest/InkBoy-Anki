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

mod drawing;
use drawing::{block, center, header, line, plain, wrap};
mod fractions;
use fractions::{quantity, stacked_quantity};
mod precision;
use precision::precision_card;
mod quantities;
use quantities::render_quantity;
mod metadata;
use metadata::{Side, field_count, metadata, parse_side, sides, validate};
mod generic;
mod groups;
use generic::generic;
mod detail;
use detail::{detail_lines, heading, label, render_detail};
mod context;
use context::{context_lines, context_pages, render_context};
mod sections;
use sections::sections;
mod ffi;
pub use ffi::{
    inkboy_card_supported, inkboy_card_supported_layout, inkboy_render_card,
    inkboy_render_card_from_template, inkboy_render_card_with_audio, inkboy_render_card_with_media,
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
unsafe fn cbytes<'a>(raw: *const c_char) -> Option<&'a [u8]> {
    if raw.is_null() {
        None
    } else {
        Some(unsafe { CStr::from_ptr(raw) }.to_bytes())
    }
}

mod render;
pub use render::RenderRequest;
use render::{Layout, Media, SectionPage, SidePage, render_side};

unsafe fn write_audio(audio: *mut u32, audio_source: *mut u32, sound: u32, source: u32) {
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
}

unsafe fn checked_metadata<'a>(
    fields: *const c_char,
    explicit: *const c_char,
) -> Option<(&'a [u8], &'a [u8], u32)> {
    let fields = unsafe { cbytes(fields) }?;
    let (raw, index) = metadata(fields, unsafe { cbytes(explicit) })?;
    validate(raw, fields, index).then_some((fields, raw, index))
}

/// # Safety
/// Same pointer contract as inkboy_render_card_with_media. The optional
/// shade buffer must be distinct from all inputs and outputs.
pub unsafe fn render_card_shaded(
    request: RenderRequest,
    pages: *mut u32,
    audio: *mut u32,
    audio_source: *mut u32,
    frame: *mut Binary,
    shades: Option<&mut [u8; BODY_BYTES]>,
) -> bool {
    let RenderRequest {
        directory,
        fields,
        explicit,
        answer,
        page,
    } = request;
    unsafe { write_audio(audio, audio_source, NONE, NONE) };
    if directory.is_null() || pages.is_null() || frame.is_null() {
        return false;
    }
    let Some((fields, raw, index)) = (unsafe { checked_metadata(fields, explicit) }) else {
        return false;
    };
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
    let mut media = Media {
        pages: 0,
        sound: NONE,
        source: NONE,
    };
    let ok = render_side(
        Layout {
            font: &mut font,
            fields,
            text,
        },
        frame,
        (raw, index),
        SidePage { answer, page },
        &mut media,
    );
    font.close();
    unsafe {
        pages.write(media.pages);
    }
    unsafe { write_audio(audio, audio_source, media.sound, media.source) };
    ok
}
