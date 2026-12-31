use super::{FRAME_BYTES, Font, Surface, slice};
/// # Safety
/// Font must point to a valid initialized Font.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_font_close(font: *mut Font) {
    if let Some(font) = unsafe { font.as_mut() } {
        font.close();
    }
}

/// # Safety
/// Font must point to a valid initialized Font.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_font_open(font: *mut Font, size: u32) -> bool {
    unsafe { font.as_mut() }.is_some_and(|font| font.open(size))
}

/// # Safety
/// Font must be initialized and text readable for length codepoints.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_font_width(font: *mut Font, text: *const u32, length: usize) -> u32 {
    let Some(font) = (unsafe { font.as_ref() }) else {
        return 0;
    };
    if length == 0 || text.is_null() {
        return 0;
    }
    font.width(unsafe { slice::from_raw_parts(text, length) })
}

/// # Safety
/// Font must be initialized, frame writable for 5000 bytes, and text readable for length codepoints.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ink_font_draw(
    font: *mut Font,
    frame: *mut u8,
    x: i32,
    y: i32,
    text: *const u32,
    length: usize,
) -> bool {
    let Some(font) = (unsafe { font.as_ref() }) else {
        return false;
    };
    if frame.is_null() || (length != 0 && text.is_null()) {
        return false;
    }
    let text = if length == 0 {
        &[]
    } else {
        unsafe { slice::from_raw_parts(text, length) }
    };
    font.draw(
        &mut Surface {
            mono: unsafe { slice::from_raw_parts_mut(frame, FRAME_BYTES) },
            shades: None,
        },
        x,
        y,
        text,
    )
}
