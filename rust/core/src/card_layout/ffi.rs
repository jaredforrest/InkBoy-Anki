use super::{c_char, cbytes, metadata, ptr, validate};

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
