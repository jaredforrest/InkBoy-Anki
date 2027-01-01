//! Release the serial logger for the USB host and restore it exactly once.
//! The SDK copies the callbacks and serializes them around host start/stop.
use super::{c_char, c_void};
use crate::exclusive::Exclusive;

#[cfg(target_arch = "xtensa")]
type Logger = unsafe extern "C" fn(*const c_char, core::ffi::VaList<'_>) -> i32;

// The host SDK fake only stores and returns the function pointer. The test
// invokes our Rust callback directly with an opaque, unused argument.
#[cfg(not(target_arch = "xtensa"))]
type Logger = unsafe extern "C" fn(*const c_char, *mut c_void) -> i32;

static PREVIOUS: Exclusive<Option<Logger>> = Exclusive::new(None);
unsafe extern "C" {
    fn esp_log_set_vprintf(logger: Logger) -> Logger;
}
#[cfg(target_arch = "xtensa")]
extern "C" fn discard(_: *const c_char, _: core::ffi::VaList<'_>) -> i32 {
    0
}
#[cfg(not(target_arch = "xtensa"))]
extern "C" fn discard(_: *const c_char, _: *mut c_void) -> i32 {
    0
}

pub(super) extern "C" fn release(_: *mut c_void) {
    if let Some(mut previous) = PREVIOUS.try_lock()
        && previous.is_none()
    {
        // SAFETY: The static discard hook matches the SDK log ABI and the guard preserves the displaced callback.
        *previous = Some(unsafe { esp_log_set_vprintf(discard) });
    }
}
pub(super) extern "C" fn restore(_: *mut c_void) {
    if let Some(mut previous) = PREVIOUS.try_lock()
        && let Some(logger) = previous.take()
    {
        // SAFETY: Restore exactly the function pointer returned by the SDK during console release.
        unsafe {
            esp_log_set_vprintf(logger);
        }
    }
}
