use super::{
    Binary, RenderOutputs, RenderRequest, c_char, cbytes, metadata, ptr, render_card_shaded,
    validate,
};

/// # Safety
/// Strings must be valid C strings or optional null metadata.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_card_supported_layout(
    _deck: *const c_char,
    fields: *const c_char,
    explicit: *const c_char,
) -> bool {
    // SAFETY: the caller lends the fields C string until layout validation returns.
    let Some(fields) = (unsafe { cbytes(fields) }) else {
        return false;
    };
    // SAFETY: explicit may be null, otherwise it shares the input string lifetime.
    metadata(fields, unsafe { cbytes(explicit) })
        .is_some_and(|(raw, index)| validate(raw, fields, index))
}
/// # Safety
/// Strings must be valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_card_supported(deck: *const c_char, fields: *const c_char) -> bool {
    // SAFETY: a null template selects embedded metadata without borrowing a second string.
    unsafe { inkboy_card_supported_layout(deck, fields, ptr::null()) }
}
/// # Safety
/// Keep input C strings readable and unchanged through return. Explicit metadata
/// and audio destinations may be null. Non-null outputs must be disjoint from
/// one another and the inputs, aligned and writable for a u32 or 5000 frame bytes.
/// Audio slots are initialized even if rendering fails.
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
    // SAFETY: pass through the caller’s independent outputs and supply no separate shade plane.
    unsafe {
        render_card_shaded(
            RenderRequest {
                directory,
                fields,
                explicit,
                answer,
                page,
            },
            RenderOutputs {
                pages,
                audio,
                audio_source,
            },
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
    // SAFETY: the template entry point accepts the same buffers and omits only the source slot.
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
    // SAFETY: null selects the layout embedded in fields. The supplied audio destination is unchanged.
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
    // SAFETY: no audio result is requested. Pages and the full frame retain their original bounds.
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
