pub(super) use crate::device_status::esp_timer_get_time;
use super::{Handle, Plan, Timing, c_void};

unsafe extern "C" {
    pub(super) fn heap_caps_calloc(count: usize, size: usize, caps: u32) -> *mut c_void;
    pub(super) fn heap_caps_free(memory: *mut c_void);
    pub(super) fn heap_caps_get_free_size(caps: u32) -> usize;
    pub(super) fn heap_caps_get_largest_free_block(caps: u32) -> usize;
    pub(super) fn gray_plan_parallel_init() -> bool;
    pub(super) fn gray_plan_parallel_deinit();
    pub(super) fn gray_plan_parallel_active() -> bool;
    pub(super) fn gray_plan_parallel_acceleration_bytes() -> usize;
    pub(super) fn gray_plan_parallel_seed(p: *mut Plan, frame: *const u8);
    pub(super) fn gray_plan_parallel_target(p: *mut Plan, frame: *const u8, game: *const u8);
    pub(super) fn gray_plan_parallel_prepare(
        p: *mut Plan,
        frame: *const u8,
        game: *const u8,
        b: *mut u8,
        w: *mut u8,
    ) -> u32;
    pub(super) fn gray_plan_parallel_prepare_pair(
        p: *mut Plan,
        frame: *const u8,
        game: *const u8,
        b: *mut u8,
        w: *mut u8,
        fb: *mut u8,
        fw: *mut u8,
        holds: u32,
    ) -> u32;
    pub(super) fn gray_plan_parallel_complete(p: *mut Plan, b: *const u8, w: *const u8);
    pub(super) fn gray_plan_parallel_complete_pair(
        p: *mut Plan,
        b: *const u8,
        w: *const u8,
        fb: *const u8,
        fw: *const u8,
    );
    pub(super) fn gray_plan_parallel_complete_begin(
        p: *mut Plan,
        b: *const u8,
        w: *const u8,
        fb: *const u8,
        fw: *const u8,
    ) -> bool;
    pub(super) fn gray_plan_parallel_complete_join();
    pub(super) fn ssd1681_vendor_adopt(d: Handle, frame: *const u8, len: usize) -> i32;
    pub(super) fn ssd1681_vendor_full(
        d: Handle,
        frame: *const u8,
        len: usize,
        timing: *mut Timing,
    ) -> i32;
    pub(super) fn ssd1681_vendor_partial(
        d: Handle,
        frame: *const u8,
        len: usize,
        timing: *mut Timing,
    ) -> i32;
    pub(super) fn ssd1681_vendor_enable_mixed(d: Handle) -> i32;
    pub(super) fn ssd1681_vendor_set_mixed_frames(d: Handle, frames: u32) -> i32;
    pub(super) fn ssd1681_vendor_set_fast_transport(d: Handle, enabled: bool) -> i32;
    pub(super) fn ssd1681_vendor_gray_frame_rate(d: Handle, code: u32) -> i32;
    pub(super) fn ssd1681_vendor_gray_strength(d: Handle, preset: u32) -> i32;
    pub(super) fn ssd1681_vendor_gray_wave_mode(d: Handle, mode: u32) -> i32;
    pub(super) fn ssd1681_vendor_mixed_resume(d: Handle, timing: *mut Timing) -> i32;
    pub(super) fn ssd1681_vendor_mixed_scan(
        d: Handle,
        black: *const u8,
        white: *const u8,
        len: usize,
        timing: *mut Timing,
    ) -> i32;
    pub(super) fn ssd1681_vendor_gray_wave_scan(
        d: Handle,
        black: *const u8,
        white: *const u8,
        special: *const u8,
        len: usize,
        timing: *mut Timing,
    ) -> i32;
    pub(super) fn ssd1681_vendor_mixed_upload_all_next(d: Handle);
    pub(super) fn ssd1681_analog_power(d: Handle, on: bool, timing: *mut Timing) -> i32;
    pub(super) fn vTaskDelay(ticks: u32);
}

pub(super) fn free_internal() -> usize {
    // SAFETY: The allocator accepts the internal-memory capability alone for statistics.
    unsafe { heap_caps_get_free_size(1 << 11) }
}

pub(super) fn largest_internal() -> usize {
    // SAFETY: Querying the largest block for internal memory returns a byte count by value.
    unsafe { heap_caps_get_largest_free_block(1 << 11) }
}
