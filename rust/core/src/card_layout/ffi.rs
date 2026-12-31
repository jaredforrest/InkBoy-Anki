use super::{Binary, RenderRequest, c_char, cbytes, metadata, ptr, render_card_shaded, validate};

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
            RenderRequest {
                directory,
                fields,
                explicit,
                answer,
                page,
            },
            pages,
            audio,
            audio_source,
            frame,
            None,
        )
    }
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
