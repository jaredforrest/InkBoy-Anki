//! Grayscale tuning menus and transactional backend/profile updates.
use crate::device_status::screen_failed;
use crate::{
    display_preset::{Preset, active_preset, display_preset_set_active},
    exclusive::Critical,
    gray_profile::valid as profile_valid,
};
use core::{
    ffi::{CStr, c_char, c_int},
    fmt::{self, Write},
    ptr,
};
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GrayConfig {
    version: u8,
    dose: [[u8; 4]; 4],
    retarget_gain: u8,
    scan_policy: u8,
}
crate::target_abi::layout!(GrayConfig, GRAY_CONFIG_T_SIZE, GRAY_CONFIG_T_ALIGN,
    version => GRAY_CONFIG_T_version,
    dose => GRAY_CONFIG_T_dose,
    retarget_gain => GRAY_CONFIG_T_retarget_gain,
    scan_policy => GRAY_CONFIG_T_scan_policy,
);
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Adaptive {
    history_mode: u8,
    weak_wl: u8,
    return_delta: [i8; 6],
    reverse_percent: [u8; 6],
}
crate::target_abi::layout!(Adaptive, GRAY_ADAPTIVE_T_SIZE, GRAY_ADAPTIVE_T_ALIGN,
    history_mode => GRAY_ADAPTIVE_T_history_mode,
    weak_wl => GRAY_ADAPTIVE_T_weak_wl,
    return_delta => GRAY_ADAPTIVE_T_return_delta,
    reverse_percent => GRAY_ADAPTIVE_T_reverse_percent,
);
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Profile {
    version: u8,
    tuning: GrayConfig,
    strength: u8,
    immediate: u8,
    holds_lo: u8,
    holds_hi: u8,
    adaptive: Adaptive,
}
crate::target_abi::layout!(Profile, GRAY_PROFILE_T_SIZE, GRAY_PROFILE_T_ALIGN,
    version => GRAY_PROFILE_T_version,
    tuning => GRAY_PROFILE_T_tuning,
    strength => GRAY_PROFILE_T_strength,
    immediate => GRAY_PROFILE_T_immediate,
    holds_lo => GRAY_PROFILE_T_holds_lo,
    holds_hi => GRAY_PROFILE_T_holds_hi,
    adaptive => GRAY_PROFILE_T_adaptive,
);
const DEFAULT_CONFIG: GrayConfig = GrayConfig {
    version: 1,
    dose: if cfg!(feature = "gdem") {
        [[0, 3, 4, 10], [5, 0, 3, 6], [6, 3, 0, 5], [9, 4, 2, 0]]
    } else {
        [[0, 2, 4, 7], [4, 0, 2, 6], [4, 3, 0, 5], [7, 6, 3, 0]]
    },
    retarget_gain: 2,
    scan_policy: 0,
};
const DEFAULT_ADAPTIVE: Adaptive = if cfg!(feature = "gdem") {
    Adaptive {
        history_mode: 3,
        weak_wl: 0,
        return_delta: [-2, -1, 0, 0, 0, -1],
        reverse_percent: [150, 0, 150, 200, 0, 0],
    }
} else {
    Adaptive {
        history_mode: 3,
        weak_wl: 0,
        return_delta: [-1, 0, 0, 0, 0, 0],
        reverse_percent: [150, 0, 0, 0, 0, 0],
    }
};
const DEFAULT_HOLDS: u16 = if cfg!(feature = "gdem") {
    0x8463
} else {
    0xe667
};
static PROFILE: Critical<Profile> = Critical::new(Profile {
    version: 3,
    tuning: DEFAULT_CONFIG,
    strength: 0,
    immediate: 1,
    holds_lo: DEFAULT_HOLDS as u8,
    holds_hi: (DEFAULT_HOLDS >> 8) as u8,
    adaptive: DEFAULT_ADAPTIVE,
});

unsafe extern "C" {
    fn fast_display_set_gray_config(config: *const GrayConfig) -> c_int;
    fn fast_display_set_gray_strength(value: u32) -> c_int;
    fn fast_display_set_gray_immediate(value: u32) -> c_int;
    fn fast_display_set_gray_holds(value: u32) -> c_int;
    fn fast_display_reserve_gray_adaptive(config: *const Adaptive) -> c_int;
    fn fast_display_set_gray_adaptive(config: *const Adaptive) -> c_int;
    fn menu_choose(
        title: *const c_char,
        subtitle: *const c_char,
        items: *const *const c_char,
        count: u32,
        selected: *mut u32,
        direction: *mut c_int,
    ) -> c_int;
    fn menu_notice(title: *const c_char, line1: *const c_char, line2: *const c_char);
    fn gray_settings_ui_transition_test();
    #[cfg(target_arch = "xtensa")]
    fn esp_log_write(level: c_int, tag: *const c_char, format: *const c_char, ...);
    #[cfg(not(target_arch = "xtensa"))]
    fn host_log(level: c_char, tag: *const c_char, format: *const c_char, ...);
}
macro_rules! log {
    ($format:expr $(,$value:expr)*) => {{
        #[cfg(target_arch="xtensa")]
        unsafe{esp_log_write(3,c"player".as_ptr(),$format.as_ptr() $(,$value)*);}
        #[cfg(not(target_arch="xtensa"))]
        unsafe{host_log(b'I' as c_char,c"player".as_ptr(),$format.as_ptr() $(,$value)*);}
    }}
}

mod adaptive;
mod backend;
mod doses;
mod menu;
mod serialization;
mod tuning;
mod transition;

pub use adaptive::{gray_adaptive_route_settings, gray_adaptive_settings};
use backend::{adaptive_save, holds_save, immediate_save, settings_save, strength_save};
pub use backend::{gray_settings_ui_activate, gray_settings_ui_load};
use doses::dose_settings;
use menu::{Label, choose};
pub use tuning::gray_settings_ui_open;

#[unsafe(no_mangle)]
pub extern "C" fn gray_profile_current() -> Profile {
    PROFILE.with(|profile| *profile)
}

#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_gray_profile_seed(profile: Profile) {
    PROFILE.with(|current| *current = profile);
}

impl Profile {
    fn holds(&self) -> u16 {
        u16::from_le_bytes([self.holds_lo, self.holds_hi])
    }
}

fn voltage_locked() -> bool {
    if cfg!(feature = "gdem") {
        notice(
            c"FIXED SETTING",
            c"THIS PANEL KEEPS ITS",
            c"FACTORY VOLTAGES",
        );
        true
    } else {
        false
    }
}
fn notice(title: &CStr, line1: &CStr, line2: &CStr) {
    // SAFETY: The settings task retains all notice text for the blocking menu call.
    unsafe {
        menu_notice(title.as_ptr(), line1.as_ptr(), line2.as_ptr());
    }
}
fn error(first: &CStr, last: &CStr) {
    notice(c"SETTINGS ERROR", first, last);
}
fn retarget(c: GrayConfig) -> u32 {
    50 + 25 * u32::from(c.retarget_gain)
}
