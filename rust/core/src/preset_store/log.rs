#[cfg(target_arch = "xtensa")]
use super::esp_log_write;
use super::{Path, preset_json_status_name};
#[cfg(not(target_arch = "xtensa"))]
use super::{c_char, host_log};

pub(super) fn log_invalid(path: &Path<192>, status: u32) {
    let name = preset_json_status_name(status);
    #[cfg(target_arch = "xtensa")]
    // SAFETY: Both %s arguments point to terminated path and decoder status strings.
    unsafe {
        esp_log_write(
            2,
            c"presets".as_ptr(),
            c"ignoring %s: %s\n".as_ptr(),
            path.ptr(),
            name,
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: The host warning consumes the path and static status synchronously as %s.
    unsafe {
        host_log(
            b'W' as c_char,
            c"presets".as_ptr(),
            c"ignoring %s: %s".as_ptr(),
            path.ptr(),
            name,
        );
    }
}
pub(super) fn log_reserved(path: &Path<192>) {
    #[cfg(target_arch = "xtensa")]
    // SAFETY: The reserved-name diagnostic borrows one terminated path for its single %s.
    unsafe {
        esp_log_write(
            3,
            c"presets".as_ptr(),
            c"skipping %s: the name Default is reserved\n".as_ptr(),
            path.ptr(),
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: The host log reads the live Path as a C string before returning.
    unsafe {
        host_log(
            b'I' as c_char,
            c"presets".as_ptr(),
            c"skipping %s: the name Default is reserved".as_ptr(),
            path.ptr(),
        );
    }
}
