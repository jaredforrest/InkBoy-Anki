//! Shared by independently linked menu, screen and application backends.
use core::ffi::c_char;

/// Only the initialized prefix of the label table may be read during the call.
#[repr(C)]
pub struct MenuRows {
    pub items: *const *const c_char,
    pub count: u32,
}

impl MenuRows {
    pub const fn prefix(items: *const *const c_char, count: u32) -> Self {
        Self { items, count }
    }
}
