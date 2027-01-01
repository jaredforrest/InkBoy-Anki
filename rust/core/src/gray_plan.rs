//! Optical-state planner for the serial grayscale path. Pixel layout and tuning
//! are shared with the existing parallel worker through the stable C ABI.
use crate::viewport::{CLASSIC, View};
use core::slice;

mod completion;
mod dose;
mod policy;
mod pulses;
pub(crate) use dose::{base_budget, delivered_level, gray_routes, route, scaled_budgets};
mod targets;
pub use completion::{gray_plan_complete, gray_plan_complete_pair};
pub use pulses::{gray_plan_masks, gray_plan_prepare, gray_plan_prepare_pair};
pub use targets::gray_plan_target;

const PIXELS: usize = 40000;
const BYTES: usize = PIXELS / 8;
pub(crate) const MAX_DOSE: usize = 12;
const ROUTES: usize = 6;
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub version: u8,
    pub dose: [[u8; 4]; 4],
    pub retarget_gain: u8,
    pub scan_policy: u8,
}
crate::target_abi::layout!(Config, GRAY_CONFIG_T_SIZE, GRAY_CONFIG_T_ALIGN,
    version => GRAY_CONFIG_T_version,
    dose => GRAY_CONFIG_T_dose,
    retarget_gain => GRAY_CONFIG_T_retarget_gain,
    scan_policy => GRAY_CONFIG_T_scan_policy,
);
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Adaptive {
    pub history_mode: u8,
    pub weak_wl: u8,
    pub return_delta: [i8; 6],
    pub reverse_percent: [u8; 6],
}
crate::target_abi::layout!(Adaptive, GRAY_ADAPTIVE_T_SIZE, GRAY_ADAPTIVE_T_ALIGN,
    history_mode => GRAY_ADAPTIVE_T_history_mode,
    weak_wl => GRAY_ADAPTIVE_T_weak_wl,
    return_delta => GRAY_ADAPTIVE_T_return_delta,
    reverse_percent => GRAY_ADAPTIVE_T_reverse_percent,
);
pub const DEFAULT_CONFIG: Config = Config {
    version: 1,
    dose: if cfg!(feature = "gdem") {
        [[0, 3, 4, 10], [5, 0, 3, 6], [6, 3, 0, 5], [9, 4, 2, 0]]
    } else {
        [[0, 2, 4, 7], [4, 0, 2, 6], [4, 3, 0, 5], [7, 6, 3, 0]]
    },
    retarget_gain: 2,
    scan_policy: 0,
};
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct History {
    pub origin: u8,
    pub black_steps: u8,
    pub white_steps: u8,
}
crate::target_abi::layout!(History, GRAY_HISTORY_T_SIZE, GRAY_HISTORY_T_ALIGN,
    origin => GRAY_HISTORY_T_origin,
    black_steps => GRAY_HISTORY_T_black_steps,
    white_steps => GRAY_HISTORY_T_white_steps,
);
#[repr(C)]
pub struct Plan {
    pub pixel: [u16; PIXELS],
    pub active: [u8; BYTES],
    pub previous_binary: [u8; BYTES],
    pub previous_game: [u8; 10000],
    pub pending: u32,
    pub config: Config,
    pub had_game: bool,
    pub view: View,
    pub had_view: View,
    pub history: *mut History,
    pub history_mode: u32,
    pub history_returns: u32,
    pub history_reversals: u32,
    pub adaptive: Adaptive,
    pub adaptive_configured: bool,
    pub weak_wl: [u8; BYTES],
}
crate::target_abi::layout!(Plan, GRAY_PLAN_T_SIZE, GRAY_PLAN_T_ALIGN,
    pixel => GRAY_PLAN_T_pixel,
    active => GRAY_PLAN_T_active,
    previous_binary => GRAY_PLAN_T_previous_binary,
    previous_game => GRAY_PLAN_T_previous_game,
    pending => GRAY_PLAN_T_pending,
    config => GRAY_PLAN_T_config,
    had_game => GRAY_PLAN_T_had_game,
    view => GRAY_PLAN_T_view,
    had_view => GRAY_PLAN_T_had_view,
    history => GRAY_PLAN_T_history,
    history_mode => GRAY_PLAN_T_history_mode,
    history_returns => GRAY_PLAN_T_history_returns,
    history_reversals => GRAY_PLAN_T_history_reversals,
    adaptive => GRAY_PLAN_T_adaptive,
    adaptive_configured => GRAY_PLAN_T_adaptive_configured,
    weak_wl => GRAY_PLAN_T_weak_wl,
);
pub fn valid(config: &Config) -> bool {
    config.version == 1
        && config.retarget_gain <= 4
        && config.scan_policy <= 1
        && config.dose.iter().enumerate().all(|(a, row)| {
            row.iter().enumerate().all(|(b, &dose)| {
                if a == b {
                    dose == 0
                } else {
                    (1..=MAX_DOSE as u8).contains(&dose)
                }
            })
        })
}
fn classic(view: View) -> View {
    if view.width == 0 { CLASSIC } else { view }
}
fn level(pixel: u16) -> usize {
    usize::from(pixel & 255)
}
fn remaining(pixel: u16) -> usize {
    usize::from((pixel >> 8) & 15)
}
fn target(pixel: u16) -> usize {
    usize::from((pixel >> 12) & 3)
}
fn source(pixel: u16) -> usize {
    usize::from(pixel >> 14)
}
fn pack(level: usize, remaining: usize, target: usize, source: usize) -> u16 {
    (level | (remaining << 8) | (target << 12) | (source << 14)) as u16
}
/// # Safety
/// p is initialized with valid owned buffers and optional writable history; binary is a distinct readable
/// 5000-byte frame. No worker may be active.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_seed(p: *mut Plan, binary: *const u8) {
    // SAFETY: no workers are active and the caller exclusively owns this initialized plan.
    let p = unsafe { &mut *p };
    // SAFETY: seeding borrows the separate 5000-byte input for this call only.
    let binary = unsafe { slice::from_raw_parts(binary, BYTES) };
    if !valid(&p.config) {
        p.config = DEFAULT_CONFIG;
    }
    for i in 0..PIXELS {
        let shade = if binary[i / 8] & (128 >> (i % 8)) != 0 {
            3
        } else {
            0
        };
        p.pixel[i] = pack(shade * 64, 0, shade, shade);
        if !p.history.is_null() {
            // SAFETY: initialized plans with history provide one writable slot for each of PIXELS.
            unsafe {
                p.history.add(i).write(History {
                    origin: 4,
                    ..History::default()
                });
            }
        }
    }
    p.pending = 0;
    p.active.fill(0);
    p.weak_wl.fill(0);
    p.previous_binary.copy_from_slice(binary);
    p.had_game = false;
    p.history_returns = 0;
    p.history_reversals = 0;
}
