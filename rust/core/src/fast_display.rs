//! Fast display session, pulse delivery and mode switching. The SSD1681
//! driver remains the only implementation allowed to issue hardware commands.
use crate::{
    display_drive::{
        DriveCounters, PulseBudget, drive_counters_complete, drive_counters_prepare,
        drive_counters_seed,
    },
    exclusive::Exclusive,
    gray_doses::{Doses, Scans, gray_doses_apply},
    gray_plan::{Adaptive, Config, DEFAULT_CONFIG, History, Plan, valid},
    viewport::{CLASSIC, View},
};
use core::{
    cell::UnsafeCell,
    ffi::{c_char, c_void},
    mem, ptr, slice,
};
const FRAME: usize = 5000;
const INTERNAL: u32 = (1 << 11) | (1 << 2);
const PSRAM: u32 = (1 << 10) | (1 << 2);
const INVALID_ARG: i32 = 0x102;
const INVALID_STATE: i32 = 0x103;
const NO_MEM: i32 = 0x101;
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Dither = 0,
    Gray = 1,
    Standard = 2,
}

impl TryFrom<u32> for Mode {
    type Error = ();
    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Dither),
            1 => Ok(Self::Gray),
            2 => Ok(Self::Standard),
            _ => Err(()),
        }
    }
}
type Handle = *mut c_void;
#[repr(C)]
#[derive(Default)]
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
mod buffers;
use buffers::{BLACK, DEFAULT_ADAPTIVE, EMPTY_DOSES, FOLLOW_BLACK, FOLLOW_WHITE, PREVIOUS, WHITE};
struct State {
    drive: *mut DriveCounters,
    dither: PulseBudget,
    gray: *mut Plan,
    parallel_active: bool,
    settings: Config,
    game: *const u8,
    view: View,
    costs: [i64; 8],
    cost_next: usize,
    strength: u32,
    applied_strength: u32,
    immediate: bool,
    last_scans: u32,
    holds: u32,
    adaptive: Adaptive,
    wave_applied: u32,
    history: *mut History,
    weak: *mut u8,
    doses: Doses,
    owner: Handle,
    selected: Mode,
    updates: u32,
    standard_scans: u32,
    prepared: bool,
    last_start: i64,
    hold_pending: bool,
    scan_cost: i64,
}
// SAFETY: State owns the allocated driver resources. The exclusive guard is
// held for every operation that can access its pointers or mutable frame buffers.
// Hardware-facing calls still require the display task's valid handle.
unsafe impl Send for State {}

static STATE: Exclusive<State> = Exclusive::new(State {
    drive: ptr::null_mut(),
    dither: PulseBudget { black: 8, white: 8 },
    gray: ptr::null_mut(),
    parallel_active: false,
    settings: DEFAULT_CONFIG,
    game: ptr::null(),
    view: CLASSIC,
    costs: [0; 8],
    cost_next: 0,
    strength: 0,
    applied_strength: 0,
    immediate: true,
    last_scans: 0,
    holds: if cfg!(feature = "gdem") {
        0x8463
    } else {
        0xe667
    },
    adaptive: DEFAULT_ADAPTIVE,
    wave_applied: 0,
    history: ptr::null_mut(),
    weak: ptr::null_mut(),
    doses: EMPTY_DOSES,
    owner: ptr::null_mut(),
    selected: Mode::Dither,
    updates: 0,
    standard_scans: 0,
    prepared: false,
    last_start: 0,
    hold_pending: false,
    scan_cost: 40000,
});
macro_rules! log {
    ($format:expr $(,$arg:expr)*) => {{
        #[cfg(target_arch="xtensa")] #[allow(unused_unsafe)] unsafe {
            unsafe extern "C"{fn esp_log_write(level:i32,tag:*const c_char,format:*const c_char,...);}
            esp_log_write(3,c"fast_display".as_ptr(),$format.as_ptr() $(,$arg)*);
        }
        #[cfg(not(target_arch="xtensa"))] #[allow(unused_unsafe)] unsafe {
            unsafe extern "C"{fn host_log(level:c_char,tag:*const c_char,format:*const c_char,...);}
            host_log(b'I' as c_char,c"fast_display".as_ptr(),$format.as_ptr() $(,$arg)*);
        }
    }}
}
fn now() -> i64 {
    esp_timer_get_time()
}
fn delay(us: i64) {
    if us > 0 {
        // SAFETY: The display task delays itself only for a positive interval.
        unsafe {
            vTaskDelay(((us + 999) / 1000) as u32);
        }
    }
}
fn drive_period(mode: Mode) -> i64 {
    if mode == Mode::Gray { 15000 } else { 30000 }
}
mod ffi;
use ffi::{
    esp_timer_get_time, gray_plan_parallel_acceleration_bytes, gray_plan_parallel_active,
    gray_plan_parallel_complete, gray_plan_parallel_complete_begin,
    gray_plan_parallel_complete_join, gray_plan_parallel_complete_pair, gray_plan_parallel_deinit,
    gray_plan_parallel_init, gray_plan_parallel_prepare, gray_plan_parallel_prepare_pair,
    gray_plan_parallel_seed, gray_plan_parallel_target, heap_caps_calloc, heap_caps_free,
    ssd1681_analog_power, ssd1681_vendor_adopt, ssd1681_vendor_enable_mixed, ssd1681_vendor_full,
    ssd1681_vendor_gray_frame_rate, ssd1681_vendor_gray_strength, ssd1681_vendor_gray_wave_mode,
    ssd1681_vendor_gray_wave_scan, ssd1681_vendor_mixed_resume, ssd1681_vendor_mixed_scan,
    ssd1681_vendor_mixed_upload_all_next, ssd1681_vendor_partial,
    ssd1681_vendor_set_fast_transport, ssd1681_vendor_set_mixed_frames, vTaskDelay,
};
mod config;
pub use config::{
    fast_display_gray_last_scans, fast_display_reserve_gray_adaptive,
    fast_display_set_dither_pulses, fast_display_set_gray_adaptive, fast_display_set_gray_config,
    fast_display_set_gray_doses, fast_display_set_gray_game, fast_display_set_gray_game_view,
    fast_display_set_gray_holds, fast_display_set_gray_immediate, fast_display_set_gray_strength,
    fast_display_standard_last_scans,
};
mod session;
pub use session::{
    fast_display_adopt, fast_display_finish, fast_display_full, fast_display_pending,
    fast_display_update, fast_display_wait_slot,
};
#[cfg(not(target_arch = "xtensa"))]
mod fixtures;
mod gray;
mod reference;
mod resources;
mod update;
#[cfg(not(target_arch = "xtensa"))]
pub use fixtures::{
    inkboy_test_display_adaptive, inkboy_test_display_cost, inkboy_test_display_counters,
    inkboy_test_display_gray, inkboy_test_display_history, inkboy_test_display_hold_pending,
    inkboy_test_display_last_start, inkboy_test_display_mask, inkboy_test_display_owner,
    inkboy_test_display_set_prepared, inkboy_test_display_strength,
    inkboy_test_display_weak_buffers,
};
mod scan;
#[cfg(any(target_arch = "xtensa", feature = "game-session"))]
pub(crate) use session::analog_off;
pub use session::wake_time;
