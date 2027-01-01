//! The native 200x200 card renderer, shared by all Anki decks.
use crate::{
    card_sections::{self, Kind, Section},
    card_text::{Text, fraction},
    font::{BODY_BYTES, Font, Surface as Frame},
};
use core::{
    ffi::{CStr, c_char},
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
pub use ffi::{inkboy_card_supported, inkboy_card_supported_layout};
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

mod scratch;
use scratch::Scratch;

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
        // SAFETY: non-null layout inputs are NUL-terminated and borrowed only during rendering or validation.
        Some(unsafe { CStr::from_ptr(raw) }.to_bytes())
    }
}

mod render;
use render::{Layout, Media, SectionPage, SidePage, render_side};
pub use render::{RenderOutputs, RenderRequest};

unsafe fn write_audio(audio: *mut u32, audio_source: *mut u32, sound: u32, source: u32) {
    if !audio.is_null() {
        // SAFETY: a supplied field destination is writable and aligned even when rendering fails.
        unsafe {
            audio.write(sound);
        }
    }
    if !audio_source.is_null() {
        // SAFETY: the optional source slot follows the same u32 output contract as the field.
        unsafe {
            audio_source.write(source);
        }
    }
}

unsafe fn checked_metadata<'a>(
    fields: *const c_char,
    explicit: *const c_char,
) -> Option<(&'a [u8], &'a [u8], u32)> {
    // SAFETY: the request keeps its field string live until both returned slices are consumed.
    let fields = unsafe { cbytes(fields) }?;
    // SAFETY: explicit is null or an equally long-lived layout string from the same request.
    let (raw, index) = metadata(fields, unsafe { cbytes(explicit) })?;
    validate(raw, fields, index).then_some((fields, raw, index))
}

unsafe fn initialized_frame<'a>(
    frame: *mut Binary,
    shades: Option<&'a mut [u8; BODY_BYTES]>,
) -> Frame<'a> {
    // SAFETY: the non-null frame reserves one full Binary, possibly uninitialized.
    unsafe {
        ptr::write_bytes(frame, 0, 1);
    }
    Frame {
        // SAFETY: the zero fill initialized every byte, and the caller reserves exclusive frame access.
        mono: unsafe { &mut *frame },
        shades,
    }
}

/// # Safety
/// Keep all C strings readable and unchanged through return. Explicit metadata
/// and audio destinations may be null. Outputs must be disjoint from each other,
/// the shade plane and the inputs, aligned and writable for a u32 or 5000 frame
/// bytes. Audio slots are initialized even when rendering fails.
pub unsafe fn render_card_shaded(
    request: RenderRequest,
    outputs: RenderOutputs,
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
    let RenderOutputs {
        pages,
        audio,
        audio_source,
    } = outputs;
    // SAFETY: optional metadata destinations are valid on entry, including early error paths.
    unsafe { write_audio(audio, audio_source, NONE, NONE) };
    if directory.is_null() || pages.is_null() || frame.is_null() {
        return false;
    }
    // SAFETY: the render contract keeps field and template strings immutable through render_side.
    let Some((fields, raw, index)) = (unsafe { checked_metadata(fields, explicit) }) else {
        return false;
    };
    // SAFETY: the render request lends directory as a C string through all atlas opens.
    let mut font = unsafe { Font::new(directory) };
    let Some(mut scratch) = Scratch::<4>::new() else {
        return false;
    };
    let text = scratch.buffers();
    // SAFETY: frame is non-null, exclusively writable and disjoint from the optional shade plane.
    let frame = &mut unsafe { initialized_frame(frame, shades) };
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
    // SAFETY: pages passed the null check and remains a distinct aligned output slot.
    unsafe {
        pages.write(media.pages);
    }
    // SAFETY: render_side borrowed only the image buffers. Both optional audio slots remain writable.
    unsafe { write_audio(audio, audio_source, media.sound, media.source) };
    ok
}
