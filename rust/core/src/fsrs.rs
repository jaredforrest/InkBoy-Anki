//! FSRS-6 equations adapted from Open Spaced Repetition fsrs-rs (BSD-3-Clause).
//! See standalone/native/FSRS-LICENSE.txt.
use core::ffi::c_uint;

pub const WEIGHT_COUNT: usize = 21;
const MIN_STABILITY: f32 = 0.0001;
const MAX_STABILITY: f32 = 36500.0;

#[unsafe(no_mangle)]
pub static fsrs6_default_weights: [f32; WEIGHT_COUNT] = [
    0.212, 1.2931, 2.3065, 8.2956, 6.4133, 0.8334, 3.0194, 0.001, 1.8722, 0.1666, 0.796, 1.4835,
    0.0614, 0.2629, 1.6483, 0.6014, 1.8729, 0.5425, 0.0912, 0.0658, 0.1542,
];

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Memory {
    pub stability: f32,
    pub difficulty: f32,
}
crate::target_abi::layout!(Memory, FSRS_MEMORY_T_SIZE, FSRS_MEMORY_T_ALIGN,
    stability => FSRS_MEMORY_T_stability,
    difficulty => FSRS_MEMORY_T_difficulty,
);

// Keep the platform's single-precision libm during migration: using the same
// functions as the reference guarantees the same rounding at review boundaries.
unsafe extern "C" {
    pub(crate) safe fn expf(x: f32) -> f32;
    pub(crate) safe fn expm1f(x: f32) -> f32;
    pub(crate) safe fn powf(x: f32, y: f32) -> f32;
}

fn valid(w: &[f32; WEIGHT_COUNT]) -> bool {
    w[20] > 0.0 && w.iter().all(|v| v.is_finite())
}

fn initial_difficulty(w: &[f32; WEIGHT_COUNT], rating: u32) -> f32 {
    w[4] - expf(w[5] * (rating - 1) as f32) + 1.0
}

pub fn next(
    w: &[f32; WEIGHT_COUNT],
    previous: Option<Memory>,
    elapsed: u32,
    rating: u32,
) -> Option<Memory> {
    if !(1..=4).contains(&rating) || !valid(w) {
        return None;
    }
    let (stability, difficulty) = if let Some(previous) = previous {
        if !previous.stability.is_finite()
            || previous.stability <= 0.0
            || !previous.difficulty.is_finite()
        {
            return None;
        }
        let s = previous.stability.clamp(MIN_STABILITY, MAX_STABILITY);
        let d = previous.difficulty.clamp(1.0, 10.0);
        let decay = -w[20];
        let factor = powf(0.9, 1.0 / decay) - 1.0;
        let r = powf(1.0 + factor * elapsed as f32 / s, decay);
        let stability = if elapsed == 0 {
            let multiplier = expf(w[17] * (rating as f32 - 3.0 + w[18])) * powf(s, -w[19]);
            s * if rating >= 2 {
                1.0_f32.max(multiplier)
            } else {
                multiplier
            }
        } else if rating == 1 {
            let failed =
                w[11] * powf(d, -w[12]) * (powf(s + 1.0, w[13]) - 1.0) * expf((1.0 - r) * w[14]);
            failed.min(s / expf(w[17] * w[18]))
        } else {
            let hard = if rating == 2 { w[15] } else { 1.0 };
            let easy = if rating == 4 { w[16] } else { 1.0 };
            s * (expf(w[8]) * (11.0 - d) * powf(s, -w[9]) * expm1f((1.0 - r) * w[10]) * hard * easy
                + 1.0)
        };
        let delta = -w[6] * (rating as f32 - 3.0);
        let next = d + ((10.0 - d) / 9.0) * delta;
        (
            stability,
            w[7] * initial_difficulty(w, 4) + (1.0 - w[7]) * next,
        )
    } else {
        (w[(rating - 1) as usize], initial_difficulty(w, rating))
    };
    if !stability.is_finite() || !difficulty.is_finite() {
        return None;
    }
    Some(Memory {
        stability: stability.clamp(MIN_STABILITY, MAX_STABILITY),
        difficulty: difficulty.clamp(1.0, 10.0),
    })
}

pub fn interval(w: &[f32; WEIGHT_COUNT], state: Memory, retention: f32) -> Option<f32> {
    if !valid(w)
        || !retention.is_finite()
        || retention <= 0.0
        || retention >= 1.0
        || !state.stability.is_finite()
        || state.stability <= 0.0
    {
        return None;
    }
    let decay = -w[20];
    let factor = powf(0.9, 1.0 / decay) - 1.0;
    let days = (state.stability.clamp(MIN_STABILITY, MAX_STABILITY) / factor)
        * (powf(retention, 1.0 / decay) - 1.0);
    days.is_finite().then(|| days.clamp(0.0, MAX_STABILITY))
}

/// # Safety
/// Weights must contain 21 floats, previous may be null, result must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fsrs6_next(
    w: *const [f32; WEIGHT_COUNT],
    previous: *const Memory,
    elapsed: c_uint,
    rating: c_uint,
    result: *mut Memory,
) -> bool {
    // SAFETY: The caller lends an initialized array of 21 weights if non-null.
    let Some(w) = (unsafe { w.as_ref() }) else {
        return false;
    };
    if result.is_null() {
        return false;
    }
    // SAFETY: The optional previous state is initialized when present and copied before writing output.
    let Some(memory) = next(w, unsafe { previous.as_ref() }.copied(), elapsed, rating) else {
        return false;
    };
    // SAFETY: The non-null output holds one Memory and no input borrow remains active.
    unsafe { result.write(memory) };
    true
}

/// # Safety
/// Weights must contain 21 floats and days must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fsrs6_interval(
    w: *const [f32; WEIGHT_COUNT],
    state: Memory,
    retention: f32,
    days: *mut f32,
) -> bool {
    // SAFETY: The weight array remains initialized through the synchronous interval calculation.
    let Some(w) = (unsafe { w.as_ref() }) else {
        return false;
    };
    if days.is_null() {
        return false;
    }
    let Some(interval) = interval(w, state, retention) else {
        return false;
    };
    // SAFETY: The output is checked for null and the caller supplies writable space for one float.
    unsafe { days.write(interval) };
    true
}
