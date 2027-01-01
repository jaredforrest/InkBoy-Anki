//! Single-threaded fake for one isolated host regression process.
use std::ffi::{CStr, c_char, c_void};
type Text = *const c_char;
unsafe extern "C" {
    fn host_trace(format: Text, ...);
}
#[repr(C)]
pub struct Video {
    previous: [u8; 5760],
    valid: bool,
}
static mut PANEL: [u8; 5000] = [0; 5000];
static mut PACKED: [u8; 5760] = [0; 5760];
static mut VIDEO: Video = Video {
    previous: [0; 5760],
    valid: false,
};
#[unsafe(no_mangle)]
pub static mut fake_screen_failed: bool = false;
#[unsafe(no_mangle)]
pub static mut fake_screen_close_ok: bool = true;
#[unsafe(no_mangle)]
pub static mut fake_screen_message_ok: bool = true;
#[unsafe(no_mangle)]
pub static mut fake_screen_messages: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_screen_last_title: [c_char; 64] = [0; 64];
#[unsafe(no_mangle)]
pub extern "C" fn screen_panel() -> *mut u8 {
    (&raw mut PANEL).cast()
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_packed_image() -> *mut u8 {
    (&raw mut PACKED).cast()
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_video() -> *mut Video {
    &raw mut VIDEO
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_failed() -> bool {
    // SAFETY: Only the simulated display thread changes this failure flag.
    unsafe { fake_screen_failed }
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_fail() {
    // SAFETY: The single scenario thread records the display failure.
    unsafe { fake_screen_failed = true }
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_full_refresh(_: *mut c_void) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_partial_activations() -> u32 {
    1
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_present(_: bool) -> bool {
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_service() -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_service_deadline() -> i64 {
    i64::MAX
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_close() -> bool {
    // SAFETY: The test sets the close outcome before synchronous screen shutdown.
    unsafe { fake_screen_close_ok }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_message(title: Text, _: Text, _: Text, _: Text) -> bool {
    // SAFETY: The ABI supplies a terminated title disjoint from the bounded 64-byte trace buffer.
    unsafe {
        host_trace(c"screen_message(%s)".as_ptr(), title);
        fake_screen_messages += 1;
        let len = CStr::from_ptr(title).to_bytes().len().min(63);
        std::ptr::copy_nonoverlapping(title, (&raw mut fake_screen_last_title).cast(), len);
        fake_screen_last_title[len] = 0;
        fake_screen_message_ok
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_set_gray_source(_: *const u8) {}
#[unsafe(no_mangle)]
pub extern "C" fn screen_lifetime_reached() -> bool {
    false
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_updates() -> u32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_pending() -> u32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_wait_slot(_: i64) {}
#[unsafe(no_mangle)]
pub extern "C" fn screen_clean() -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn screen_take_display(_: *mut c_void, _: u32, _: bool) -> bool {
    true
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_prompt(title: Text, detail: Text) -> bool {
    // SAFETY: Forward the prompt strings for this synchronous call with static empty suffixes.
    unsafe { screen_message(title, detail, c"".as_ptr(), c"".as_ptr()) }
}
