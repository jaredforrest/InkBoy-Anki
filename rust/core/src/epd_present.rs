//! Bounded e-paper presentation, handover and analog-idle power sequencing.
use crate::device_status::esp_timer_get_time;
use crate::viewport::{CLASSIC, View};
use core::{
    ffi::{c_char, c_void},
    ptr,
};
const MAX_UPDATES: u32 = 2402 - 4;
const ANALOG_IDLE_US: i64 = 750000;
type Handle = *mut c_void;
#[repr(C)]
#[derive(Clone, Copy)]
struct Mode {
    mode: u32,
    dither_black: u8,
    dither_white: u8,
}
crate::target_abi::layout!(Mode, EPD_PRESENT_MODE_T_SIZE, EPD_PRESENT_MODE_T_ALIGN,
    mode => EPD_PRESENT_MODE_T_mode,
    dither_black => EPD_PRESENT_MODE_T_dither_black,
    dither_white => EPD_PRESENT_MODE_T_dither_white,
);
#[repr(C)]
struct Config {
    frame: *mut u8,
    mode: unsafe extern "C" fn() -> Mode,
    on_fail: unsafe extern "C" fn(),
    log_tag: *const c_char,
}
crate::target_abi::layout!(Config, EPD_PRESENT_CONFIG_T_SIZE, EPD_PRESENT_CONFIG_T_ALIGN,
    frame => EPD_PRESENT_CONFIG_T_frame,
    mode => EPD_PRESENT_CONFIG_T_mode,
    on_fail => EPD_PRESENT_CONFIG_T_on_fail,
    log_tag => EPD_PRESENT_CONFIG_T_log_tag,
);
#[repr(C)]
pub struct Presenter {
    config: Config,
    display: Handle,
    analog: bool,
    mode: u32,
    dither_black: u8,
    dither_white: u8,
    updates: u32,
    settling: u32,
    last_drive: i64,
    gray_source: *const u8,
    gray_view: View,
}
crate::target_abi::layout!(Presenter, EPD_PRESENT_T_SIZE, EPD_PRESENT_T_ALIGN,
    config => EPD_PRESENT_T_config,
    display => EPD_PRESENT_T_display,
    analog => EPD_PRESENT_T_analog,
    mode => EPD_PRESENT_T_mode,
    dither_black => EPD_PRESENT_T_dither_black,
    dither_white => EPD_PRESENT_T_dither_white,
    updates => EPD_PRESENT_T_updates,
    settling => EPD_PRESENT_T_settling,
    last_drive => EPD_PRESENT_T_last_drive,
    gray_source => EPD_PRESENT_T_gray_source,
    gray_view => EPD_PRESENT_T_gray_view,
);
#[repr(C)]
struct Timing {
    busy: i64,
    activation: i64,
    upload: i64,
    bytes: u32,
}
crate::target_abi::layout!(Timing, SSD1681_TIMING_T_SIZE, SSD1681_TIMING_T_ALIGN,
    busy => SSD1681_TIMING_T_busy_us,
    activation => SSD1681_TIMING_T_activation_us,
    upload => SSD1681_TIMING_T_upload_us,
    bytes => SSD1681_TIMING_T_upload_bytes,
);
unsafe extern "C" {
    fn fast_display_set_dither_pulses(black: u32, white: u32) -> i32;
    fn fast_display_full(display: Handle, frame: *const u8, mode: u32) -> i32;
    fn fast_display_standard_last_scans() -> u32;
    fn fast_display_gray_last_scans() -> u32;
    fn fast_display_pending(display: Handle) -> u32;
    fn fast_display_wait_slot(display: Handle, deadline: i64);
    fn fast_display_set_gray_game_view(source: *const u8, view: View);
    fn fast_display_adopt(display: Handle, frame: *const u8, mode: u32) -> i32;
    fn fast_display_update(display: Handle, frame: *const u8) -> i32;
    fn ssd1681_enable_continuous_play(display: Handle) -> i32;
    fn ssd1681_destroy(display: Handle) -> i32;
    fn ssd1681_create(config: *const c_void, display: *mut Handle) -> i32;
    fn ssd1681_power_on(display: Handle) -> i32;
    fn ssd1681_analog_power(display: Handle, on: bool, timing: *mut Timing) -> i32;
    fn esp_err_to_name(error: i32) -> *const c_char;
}
macro_rules! log {
    ($level:expr,$tag:expr,$format:expr $(,$arg:expr)* )=>{{
        #[cfg(target_arch="xtensa")]
        unsafe {unsafe extern "C"{fn esp_log_write(level:i32,tag:*const c_char,format:*const c_char,...);}
            esp_log_write(if $level==b'E'{1}else{3},$tag,$format.as_ptr() $(,$arg)*);}
        #[cfg(not(target_arch="xtensa"))]
        unsafe {unsafe extern "C"{fn host_log(level:c_char,tag:*const c_char,format:*const c_char,...);}
            host_log($level as c_char,$tag,$format.as_ptr() $(,$arg)*);}
    }}
}
/// # Safety
/// p is an initialized presenter, its frame and callbacks are valid, and d is a live display handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_full_refresh(p: *mut Presenter, d: Handle) -> i32 {
    // SAFETY: The caller lends a configured presenter and live display through the synchronous refresh.
    unsafe { (&*p).full(d) }
}
/// # Safety
/// p points to an initialized presenter owned by the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_partial_activations(p: *const Presenter) -> u32 {
    // SAFETY: The display owner permits a shared read of the active mode and scan count.
    unsafe { (&*p).activations() }
}
/// # Safety
/// p points to an initialized presenter owned by the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_lifetime_reached(p: *const Presenter) -> bool {
    // SAFETY: The caller lends an initialized presenter for this update counter query.
    unsafe { (&*p).lifetime() }
}
/// # Safety
/// p points to an initialized, uniquely borrowed presenter with a live or null display handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_extend(p: *mut Presenter) {
    // SAFETY: The caller grants exclusive access while the display lifetime is extended.
    let p = unsafe { &mut *p };
    // SAFETY: A non-null handle belongs to this presenter until close or transfer.
    if !p.display.is_null() && unsafe { ssd1681_enable_continuous_play(p.display) } == 0 {
        p.updates = 0;
    }
}
/// # Safety
/// p points to an initialized presenter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_updates(p: *const Presenter) -> u32 {
    // SAFETY: The initialized counter is read by value during the caller's borrow.
    unsafe { (*p).updates }
}
/// # Safety
/// p points to an initialized presenter owned by the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_pending(p: *const Presenter) -> u32 {
    // SAFETY: The presenter owns the handle throughout this pending query.
    unsafe { (&*p).pending() }
}
/// # Safety
/// p points to an initialized presenter owned by the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_wait_slot(p: *const Presenter, deadline: i64) {
    // SAFETY: The display task retains the presenter and its optional driver during the wait.
    unsafe {
        fast_display_wait_slot((*p).display, deadline);
    }
}
/// # Safety
/// p is uniquely borrowed. packed is null or valid for the classic packed frame until replaced.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_set_gray_source(p: *mut Presenter, packed: *const u8) {
    // SAFETY: The supplied source is either null or covers exactly the required classic viewport.
    unsafe {
        epd_present_set_gray_view(p, packed, CLASSIC);
    }
}
/// # Safety
/// p is uniquely borrowed. packed is null or valid for view.width * view.height / 4 bytes until replaced,
/// and view fits the panel.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_set_gray_view(
    p: *mut Presenter,
    packed: *const u8,
    view: View,
) {
    // SAFETY: The caller grants sole write access and retains the packed data until replacement.
    unsafe {
        (*p).gray_source = packed;
        (*p).gray_view = view;
    }
}

mod lifecycle;
mod state;
pub use lifecycle::{
    epd_present, epd_present_adopt, epd_present_clean, epd_present_close, epd_present_once,
    epd_present_service, epd_present_service_deadline, epd_present_take,
};
#[cfg(any(target_arch = "xtensa", feature = "screen"))]
mod screen;
