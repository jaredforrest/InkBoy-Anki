//! Preserve the player diagnostic tag and the host harness's severity levels.
// Callers must supply promoted C arguments matching the static format string.
macro_rules! player_log {
    ($warn:expr, $fmt:expr $(, $arg:expr)*) => {{
        use core::ffi::c_char;
        #[cfg(target_arch = "xtensa")]
        {
            unsafe extern "C" {
                fn esp_log_write(level: i32, tag: *const c_char, format: *const c_char, ...);
            }
            esp_log_write(if $warn {2} else {3}, c"player".as_ptr(), $fmt.as_ptr() $(, $arg)*);
        }
        #[cfg(not(target_arch = "xtensa"))]
        {
            unsafe extern "C" {
                fn host_log(level: c_char, tag: *const c_char, format: *const c_char, ...);
            }
            host_log((if $warn { b'W' } else { b'I' }) as c_char, c"player".as_ptr(), $fmt.as_ptr() $(, $arg)*);
        }
    }};
}
pub(crate) use player_log;
