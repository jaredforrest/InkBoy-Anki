//! Optical-state planner for the serial grayscale path. Pixel layout and tuning
//! are shared with the existing parallel worker through the stable C ABI.
use crate::viewport::{CLASSIC, View};
use core::{ptr, slice};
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
// The motion is symmetric around the target shade. Store only the
// unsigned distance traversed, independent of the absolute shade.
type StepTable = [[[u8; 2]; MAX_DOSE + 1]; 193];

const fn step_table() -> StepTable {
    let mut steps = [[[0; 2]; MAX_DOSE + 1]; 193];
    let mut distance = 0;
    while distance < 193 {
        let mut n = 1;
        while n <= MAX_DOSE {
            let first = distance / n;
            let second = if n > 1 {
                first + (distance - first) / (n - 1)
            } else {
                first
            };
            steps[distance][n] = [first as u8, second as u8];
            n += 1;
        }
        distance += 1;
    }
    steps
}

// Store in internal RAM on ESP32-S3, as this table is read in the inner pixel loop.
#[cfg_attr(target_arch = "xtensa", unsafe(link_section = ".dram1.data"))]
static STEPS: StepTable = step_table();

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
pub(crate) fn gray_routes(adaptive: &Adaptive) -> bool {
    adaptive.return_delta[4] != 0
        || adaptive.return_delta[5] != 0
        || adaptive.reverse_percent[4] != 0
        || adaptive.reverse_percent[5] != 0
}
pub(crate) fn route(from: u8, via: usize, to: usize) -> Option<usize> {
    if usize::from(from) != to {
        return None;
    }
    match (from, via) {
        (2, 0) => Some(0),
        (1, 0) => Some(1),
        (1, 3) => Some(2),
        (2, 3) => Some(3),
        (1, 2) => Some(4),
        (2, 1) => Some(5),
        _ => None,
    }
}
pub(crate) fn base_budget(config: &Config, level: usize, shade: usize) -> u8 {
    let low = level / 64;
    let fraction = level % 64;
    let high = (low + 1).min(3);
    (usize::from(config.dose[low][shade]) * (64 - fraction)
        + usize::from(config.dose[high][shade]) * fraction)
        .div_ceil(64) as u8
}

pub(crate) fn scaled_budgets(
    config: &Config,
    adaptive: &Adaptive,
    configured: bool,
) -> [[u8; MAX_DOSE + 1]; ROUTES + 1] {
    let mut budgets = [[0; MAX_DOSE + 1]; ROUTES + 1];
    for (route, scaled) in budgets.iter_mut().enumerate() {
        let gain = if route == 0 {
            50 + 25 * usize::from(config.retarget_gain)
        } else if configured {
            usize::from(adaptive.reverse_percent[route - 1])
        } else {
            150
        };
        for (budget, value) in scaled.iter_mut().enumerate() {
            *value = ((budget * gain + 50) / 100).clamp(1, MAX_DOSE) as u8;
        }
    }
    budgets
}

#[inline]
pub(crate) fn delivered_level(
    shade: usize,
    level: usize,
    remaining: usize,
    delivered: usize,
) -> usize {
    let goal = shade * 64;
    let step = usize::from(STEPS[goal.abs_diff(level)][remaining][delivered - 1]);
    if goal >= level {
        level + step
    } else {
        level - step
    }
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
/// p is initialized with valid owned buffers and optional writable history; binary is a distinct readable 5000-byte frame. No worker may be active.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_seed(p: *mut Plan, binary: *const u8) {
    let p = unsafe { &mut *p };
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
struct Policy {
    config: Config,
    adaptive: Adaptive,
    adaptive_configured: bool,
    history_mode: u32,
    returns: u32,
    reversals: u32,
    budget: [[u8; 4]; 193],
    scaled: [[u8; MAX_DOSE + 1]; ROUTES + 1],
}
impl Policy {
    fn new(p: &Plan) -> Self {
        let mut policy = Self {
            config: p.config,
            adaptive: p.adaptive,
            adaptive_configured: p.adaptive_configured,
            history_mode: p.history_mode,
            returns: p.history_returns,
            reversals: p.history_reversals,
            budget: [[0; 4]; 193],
            scaled: [[0; MAX_DOSE + 1]; ROUTES + 1],
        };
        for (level, row) in policy.budget.iter_mut().enumerate() {
            for (target, budget) in row.iter_mut().enumerate() {
                *budget = base_budget(&policy.config, level, target);
            }
        }
        policy.scaled =
            scaled_budgets(&policy.config, &policy.adaptive, policy.adaptive_configured);
        policy
    }
    fn retarget(&mut self, pixel: u16, history: Option<&mut History>, next: usize) -> (u16, bool) {
        let l = level(pixel);
        let pending = remaining(pixel) != 0;
        let old = target(pixel);
        let base = usize::from(self.budget[l][next]);
        let mut budget = if pending && base != 0 {
            usize::from(self.scaled[0][base])
        } else {
            base
        };
        if let Some(h) = history {
            let gray = self.adaptive_configured && gray_routes(&self.adaptive);
            let steps = if old == 0 {
                h.black_steps
            } else if old == 3 {
                h.white_steps
            } else if gray && h.origin < 4 {
                if old < usize::from(h.origin) {
                    h.black_steps
                } else {
                    h.white_steps
                }
            } else {
                0
            };
            if let Some(route) = if steps != 0 {
                route(h.origin, old, next)
            } else {
                None
            } && (self.adaptive_configured || route == 0)
            {
                if !pending
                    && (self.history_mode & 1) != 0
                    && l == old * 64
                    && steps == self.config.dose[h.origin as usize][old]
                {
                    let delta = if self.adaptive_configured {
                        self.adaptive.return_delta[route]
                    } else {
                        -1
                    };
                    if delta != 0 {
                        budget =
                            (base as i32 + i32::from(delta)).clamp(1, MAX_DOSE as i32) as usize;
                        self.returns += 1;
                    }
                } else if pending && base != 0 && (self.history_mode & 2) != 0 {
                    let gain = if self.adaptive_configured {
                        self.adaptive.reverse_percent[route]
                    } else {
                        150
                    };
                    if gain != 0 {
                        budget = usize::from(self.scaled[route + 1][base]);
                        self.reversals += 1;
                    }
                }
            }
            h.origin = if (next == 0 || next == 3 || gray) && !pending && l.is_multiple_of(64) {
                (l / 64) as u8
            } else {
                4
            };
            h.black_steps = 0;
            h.white_steps = 0;
        }
        let weak = self.adaptive_configured
            && self.adaptive.weak_wl != 0
            && next == 2
            && old == 3
            && !pending
            && l == 192;
        (pack(l, budget, next, (l + 32) / 64), weak)
    }
}
/// # Safety
/// p is an initialized, uniquely borrowed plan with valid geometry and optional history; binary is a readable 5000-byte frame; game is null or a distinct packed frame matching the view.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_target(p: *mut Plan, binary: *const u8, game: *const u8) {
    let p = unsafe { &mut *p };
    let binary = unsafe { slice::from_raw_parts(binary, BYTES) };
    let mut policy = Policy::new(p);
    let mut pending = p.pending;
    let view = classic(p.view);
    let old = classic(p.had_view);
    let (vx, vy, vw, vh) = (
        view.x as usize,
        view.y as usize,
        view.width as usize,
        view.height as usize,
    );
    let (ox, oy, ow, oh) = (
        old.x as usize,
        old.y as usize,
        old.width as usize,
        old.height as usize,
    );
    let row = vw / 4;
    let same = !game.is_null() && p.had_game && view == old;
    let game = if game.is_null() {
        None
    } else {
        Some(unsafe { slice::from_raw_parts(game, row * vh) })
    };
    for y in 0..200 {
        let in_new = game.is_some() && y >= vy && y < vy + vh;
        let in_old = p.had_game && y >= oy && y < oy + oh;
        let line = y * 25;
        let changed = p.previous_binary[line..line + 25] != binary[line..line + 25]
            || ((in_new || in_old)
                && (!same
                    || p.previous_game[(y - vy) * row..(y - vy + 1) * row]
                        != game.unwrap()[(y - vy) * row..(y - vy + 1) * row]));
        if !changed {
            continue;
        }
        for group in 0..50 {
            let x0 = group * 4;
            let byte = line + group / 2;
            let new_game = in_new && x0 >= vx && x0 < vx + vw;
            let old_game = in_old && x0 >= ox && x0 < ox + ow;
            let incoming = if new_game {
                let j = (y - vy) * row + (x0 - vx) / 4;
                let incoming = game.unwrap()[j];
                if same && incoming == p.previous_game[j] {
                    continue;
                }
                incoming
            } else {
                let shift = if group & 1 != 0 { 0 } else { 4 };
                let incoming = (binary[byte] >> shift) & 15;
                if !old_game && incoming == (p.previous_binary[byte] >> shift) & 15 {
                    continue;
                }
                incoming
            };
            for k in 0..4 {
                let x = x0 + k;
                let i = y * 200 + x;
                let bit = 128 >> (x % 8);
                let next = if new_game {
                    3 - ((incoming >> (2 * k)) & 3)
                } else if incoming & (8 >> k) != 0 {
                    3
                } else {
                    0
                };
                let pixel = p.pixel[i];
                if usize::from(next) == target(pixel) {
                    continue;
                }
                let was_pending = remaining(pixel) != 0;
                let history = if p.history.is_null() {
                    None
                } else {
                    Some(unsafe { &mut *p.history.add(i) })
                };
                let (value, weak) = policy.retarget(pixel, history, usize::from(next));
                p.pixel[i] = value;
                if weak {
                    p.weak_wl[i / 8] |= bit;
                } else {
                    p.weak_wl[i / 8] &= !bit;
                }
                if remaining(value) != 0 {
                    p.active[i / 8] |= bit;
                    if !was_pending {
                        pending += 1;
                    }
                } else {
                    p.active[i / 8] &= !bit;
                    if was_pending {
                        pending -= 1;
                    }
                }
            }
        }
        p.previous_binary[line..line + 25].copy_from_slice(&binary[line..line + 25]);
        if in_new {
            let start = (y - vy) * row;
            p.previous_game[start..start + row].copy_from_slice(&game.unwrap()[start..start + row]);
        }
    }
    p.had_game = game.is_some();
    if p.had_game {
        p.had_view = view;
    }
    p.pending = pending;
    p.history_returns = policy.returns;
    p.history_reversals = policy.reversals;
}
unsafe fn masks(
    p: &Plan,
    black: *mut u8,
    white: *mut u8,
    follow_black: *mut u8,
    follow_white: *mut u8,
    hold: u32,
) -> u32 {
    let mut count = 0;
    for byte in 0..BYTES {
        let mut bits = p.active[byte];
        let (mut b, mut w, mut fb, mut fw) = (0, 0, 0, 0);
        while bits != 0 {
            let shift = bits.trailing_zeros() as usize;
            let bit = 1u8 << shift;
            let pixel = p.pixel[byte * 8 + 7 - shift];
            let lighten = target(pixel) * 64 > level(pixel);
            if lighten {
                w |= bit;
            } else {
                b |= bit;
            }
            if !follow_black.is_null()
                && remaining(pixel) > 1
                && hold & (1 << (source(pixel) * 4 + target(pixel))) == 0
            {
                if lighten {
                    fw |= bit;
                } else {
                    fb |= bit;
                }
            }
            bits &= !bit;
            count += 1;
        }
        unsafe {
            black.add(byte).write(b);
            white.add(byte).write(w);
            if !follow_black.is_null() {
                follow_black.add(byte).write(fb);
                follow_white.add(byte).write(fw);
            }
        }
    }
    count
}
/// # Safety
/// p is an initialized plan; black and white each point to distinct writable 5000-byte masks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_masks(p: *const Plan, black: *mut u8, white: *mut u8) -> u32 {
    unsafe { masks(&*p, black, white, ptr::null_mut(), ptr::null_mut(), 0xffff) }
}
/// # Safety
/// p is an initialized, uniquely borrowed plan; binary has 5000 readable bytes, game is null or matches the view, and black and white are distinct writable 5000-byte masks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_prepare(
    p: *mut Plan,
    binary: *const u8,
    game: *const u8,
    black: *mut u8,
    white: *mut u8,
) -> u32 {
    unsafe {
        gray_plan_target(p, binary, game);
        gray_plan_masks(p, black, white)
    }
}
/// # Safety
/// p is an initialized plan with no active worker; binary has 5000 readable bytes; game is null or matches view; each output mask is independently writable for 5000 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_prepare_pair(
    p: *mut Plan,
    binary: *const u8,
    game: *const u8,
    black: *mut u8,
    white: *mut u8,
    fb: *mut u8,
    fw: *mut u8,
    hold: u32,
) -> u32 {
    unsafe {
        gray_plan_target(p, binary, game);
        masks(&*p, black, white, fb, fw, hold)
    }
}
unsafe fn complete(
    p: &mut Plan,
    black: *const u8,
    white: *const u8,
    follow_black: *const u8,
    follow_white: *const u8,
) {
    let mut pending = p.pending;
    let gray = p.adaptive_configured && gray_routes(&p.adaptive);
    for byte in 0..BYTES {
        let (black, white) = unsafe { (*black.add(byte), *white.add(byte)) };
        let fb = if follow_black.is_null() {
            0
        } else {
            unsafe { *follow_black.add(byte) }
        };
        let fw = if follow_white.is_null() {
            0
        } else {
            unsafe { *follow_white.add(byte) }
        };
        let mut active = p.active[byte];
        let mut bits = (black | white | fb | fw) & active;
        while bits != 0 {
            let shift = bits.trailing_zeros() as usize;
            let bit = 1u8 << shift;
            let i = byte * 8 + 7 - shift;
            let pixel = p.pixel[i];
            let shade = target(pixel);
            let l = level(pixel);
            let distance = (shade * 64) as i32 - l as i32;
            let old_remaining = remaining(pixel);
            let b = black & bit != 0;
            let w = white & bit != 0;
            let mut steps = usize::from(!(b && w) && ((distance > 0 && w) || (distance < 0 && b)));
            if !(fb & bit != 0 && fw & bit != 0)
                && ((distance > 0 && fw & bit != 0) || (distance < 0 && fb & bit != 0))
            {
                steps += 1;
            }
            let delivered = steps.min(old_remaining);
            if delivered != 0 {
                let new_level = delivered_level(shade, l, old_remaining, delivered);
                let remaining = old_remaining - delivered;
                if remaining == 0 {
                    active &= !bit;
                    pending -= 1;
                }
                p.pixel[i] = pack(new_level, remaining, shade, source(pixel));
                if !p.history.is_null() && (shade == 0 || shade == 3 || gray) {
                    let history = unsafe { &mut *p.history.add(i) };
                    let counter = if distance < 0 {
                        &mut history.black_steps
                    } else {
                        &mut history.white_steps
                    };
                    *counter = counter.saturating_add(delivered as u8);
                }
            }
            bits &= !bit;
        }
        p.active[byte] = active;
    }
    p.pending = pending;
}
/// # Safety
/// p is an initialized, uniquely borrowed plan; black and white are readable 5000-byte masks of delivered pulses.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_complete(p: *mut Plan, black: *const u8, white: *const u8) {
    unsafe {
        complete(&mut *p, black, white, ptr::null(), ptr::null());
    }
}
/// # Safety
/// p is an initialized, uniquely borrowed plan; black and white are readable 5000-byte masks; fb and fw are null or readable masks of that size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_complete_pair(
    p: *mut Plan,
    black: *const u8,
    white: *const u8,
    fb: *const u8,
    fw: *const u8,
) {
    unsafe {
        complete(&mut *p, black, white, fb, fw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_transition_moves_toward_target_and_finishes_exactly() {
        for shade in 0..4 {
            let goal = shade * 64;
            for initial in 0..193 {
                for remaining in 1..=MAX_DOSE {
                    let mut level = initial;
                    for n in (1..=remaining).rev() {
                        let next = delivered_level(shade, level, n, 1);
                        assert!(next >= level.min(goal) && next <= level.max(goal));
                        if n > 1 {
                            assert_eq!(
                                delivered_level(shade, level, n, 2),
                                delivered_level(shade, next, n - 1, 1)
                            );
                        }
                        level = next;
                    }
                    assert_eq!(level, goal);
                }
            }
        }
    }

    #[test]
    fn budget_interpolates_between_calibration_shades() {
        for level in [0, 64, 128, 192] {
            for shade in 0..4 {
                assert_eq!(
                    base_budget(&DEFAULT_CONFIG, level, shade),
                    DEFAULT_CONFIG.dose[level / 64][shade]
                );
            }
        }
    }
}
