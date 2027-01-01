use super::{FRAME_BYTES, Font, Surface, slice};
/// # Safety
/// A non-null font must be exclusively owned with either null resources
/// or the unmodified file and index from a successful open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_font_close(font: *mut Font) {
    // SAFETY: the caller yields exclusive resource ownership for closing, or null for a no-op.
    if let Some(font) = unsafe { font.as_mut() } {
        font.close();
    }
}

/// # Safety
/// Lend an exclusive initialized font with a stable C string directory
/// and only null resources or those acquired by an earlier successful open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_font_open(font: *mut Font, size: u32) -> bool {
    // SAFETY: the caller lends exclusive font state and keeps the directory valid through reload.
    unsafe { font.as_mut() }.is_some_and(|font| font.open(size))
}

/// # Safety
/// Font must be initialized and text readable for length codepoints.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_font_width(font: *mut Font, text: *const u32, length: usize) -> u32 {
    // SAFETY: the caller keeps the initialized font and its index live for the entire operation.
    let Some(font) = (unsafe { font.as_ref() }) else {
        return 0;
    };
    if length == 0 || text.is_null() {
        return 0;
    }
    // SAFETY: nonempty text is a caller-owned aligned array valid throughout the index lookup.
    font.width(unsafe { slice::from_raw_parts(text, length) })
}

/// # Safety
/// Font must be initialized and its stream reserved for drawing. Frame
/// must contain 5000 initialized, exclusively writable bytes separate from
/// the font and the length aligned readable text codepoints.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_font_draw(
    font: *mut Font,
    frame: *mut u8,
    x: i32,
    y: i32,
    text: *const u32,
    length: usize,
) -> bool {
    // SAFETY: the caller keeps the initialized font and its index live for the entire operation.
    let Some(font) = (unsafe { font.as_ref() }) else {
        return false;
    };
    if frame.is_null() || (length != 0 && text.is_null()) {
        return false;
    }
    let text = if length == 0 {
        &[]
    } else {
        // SAFETY: the nonempty input has length aligned codepoints and does not alias the mutable frame.
        unsafe { slice::from_raw_parts(text, length) }
    };
    font.draw(
        &mut Surface {
            // SAFETY: the caller reserves a full initialized monochrome panel for read-modify-write.
            mono: unsafe { slice::from_raw_parts_mut(frame, FRAME_BYTES) },
            shades: None,
        },
        x,
        y,
        text,
    )
}
