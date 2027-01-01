use super::{Font, slice};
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
