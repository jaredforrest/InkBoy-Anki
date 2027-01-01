//! Scheduling transitions for the offline reviewer.
use crate::fsrs::{self, Memory, WEIGHT_COUNT};
use core::ffi::c_uint;
const MAX_STEPS: usize = 32;
const DAY: u32 = 86400;

unsafe extern "C" {
    fn roundf(value: f32) -> f32;
}
fn round(value: f32) -> f32 {
    // SAFETY: The platform roundf accepts any f32 by value and returns a rounded f32.
    unsafe { roundf(value) }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Config {
    pub weights: [f32; WEIGHT_COUNT],
    pub desired_retention: f32,
    pub maximum_interval: u32,
    pub learning_steps: [u32; MAX_STEPS],
    pub relearning_steps: [u32; MAX_STEPS],
    pub learning_count: u32,
    pub relearning_count: u32,
    pub leech_threshold: u32,
    pub allow_short_term: bool,
    pub fsrs_enabled: bool,
    pub initial_ease: f32,
    pub hard_multiplier: f32,
    pub easy_multiplier: f32,
    pub lapse_multiplier: f32,
    pub interval_multiplier: f32,
    pub graduating_good: u32,
    pub graduating_easy: u32,
    pub minimum_lapse_interval: u32,
    pub leech_suspend: bool,
}
crate::target_abi::layout!(Config, ANKI_SCHEDULE_CONFIG_T_SIZE, ANKI_SCHEDULE_CONFIG_T_ALIGN,
    weights => ANKI_SCHEDULE_CONFIG_T_weights,
    desired_retention => ANKI_SCHEDULE_CONFIG_T_desired_retention,
    maximum_interval => ANKI_SCHEDULE_CONFIG_T_maximum_interval,
    learning_steps => ANKI_SCHEDULE_CONFIG_T_learning_steps,
    relearning_steps => ANKI_SCHEDULE_CONFIG_T_relearning_steps,
    learning_count => ANKI_SCHEDULE_CONFIG_T_learning_count,
    relearning_count => ANKI_SCHEDULE_CONFIG_T_relearning_count,
    leech_threshold => ANKI_SCHEDULE_CONFIG_T_leech_threshold,
    allow_short_term => ANKI_SCHEDULE_CONFIG_T_allow_short_term,
    fsrs_enabled => ANKI_SCHEDULE_CONFIG_T_fsrs_enabled,
    initial_ease => ANKI_SCHEDULE_CONFIG_T_initial_ease,
    hard_multiplier => ANKI_SCHEDULE_CONFIG_T_hard_multiplier,
    easy_multiplier => ANKI_SCHEDULE_CONFIG_T_easy_multiplier,
    lapse_multiplier => ANKI_SCHEDULE_CONFIG_T_lapse_multiplier,
    interval_multiplier => ANKI_SCHEDULE_CONFIG_T_interval_multiplier,
    graduating_good => ANKI_SCHEDULE_CONFIG_T_graduating_good,
    graduating_easy => ANKI_SCHEDULE_CONFIG_T_graduating_easy,
    minimum_lapse_interval => ANKI_SCHEDULE_CONFIG_T_minimum_lapse_interval,
    leech_suspend => ANKI_SCHEDULE_CONFIG_T_leech_suspend,
);

impl Default for Config {
    fn default() -> Self {
        let mut learning_steps = [0; MAX_STEPS];
        learning_steps[0] = 60;
        learning_steps[1] = 600;
        let mut relearning_steps = [0; MAX_STEPS];
        relearning_steps[0] = 600;
        Self {
            weights: fsrs::fsrs6_default_weights,
            desired_retention: 0.9,
            maximum_interval: 36500,
            learning_steps,
            relearning_steps,
            learning_count: 2,
            relearning_count: 1,
            leech_threshold: 8,
            allow_short_term: true,
            fsrs_enabled: true,
            initial_ease: 2.5,
            hard_multiplier: 1.2,
            easy_multiplier: 1.3,
            lapse_multiplier: 0.0,
            interval_multiplier: 1.0,
            graduating_good: 1,
            graduating_easy: 4,
            minimum_lapse_interval: 1,
            leech_suspend: false,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Card {
    pub kind: i32,
    pub queue: i32,
    pub due: i64,
    pub interval: u32,
    pub ease: u32,
    pub reps: u32,
    pub lapses: u32,
    pub remaining: u32,
    pub has_memory: bool,
    pub memory: Memory,
}
crate::target_abi::layout!(Card, ANKI_SCHEDULED_CARD_T_SIZE, ANKI_SCHEDULED_CARD_T_ALIGN,
    kind => ANKI_SCHEDULED_CARD_T_type,
    queue => ANKI_SCHEDULED_CARD_T_queue,
    due => ANKI_SCHEDULED_CARD_T_due,
    interval => ANKI_SCHEDULED_CARD_T_interval,
    ease => ANKI_SCHEDULED_CARD_T_ease,
    reps => ANKI_SCHEDULED_CARD_T_reps,
    lapses => ANKI_SCHEDULED_CARD_T_lapses,
    remaining => ANKI_SCHEDULED_CARD_T_remaining,
    has_memory => ANKI_SCHEDULED_CARD_T_has_memory,
    memory => ANKI_SCHEDULED_CARD_T_memory,
);

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Time {
    pub now: i64,
    pub today: u32,
    pub seconds_until_rollover: u32,
    pub elapsed_days: u32,
}
crate::target_abi::layout!(Time, ANKI_SCHEDULE_TIME_T_SIZE, ANKI_SCHEDULE_TIME_T_ALIGN,
    now => ANKI_SCHEDULE_TIME_T_now,
    today => ANKI_SCHEDULE_TIME_T_today,
    seconds_until_rollover => ANKI_SCHEDULE_TIME_T_seconds_until_rollover,
    elapsed_days => ANKI_SCHEDULE_TIME_T_elapsed_days,
);

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Review {
    pub card: Card,
    pub interval: i32,
    pub last_interval: i32,
    pub review_kind: u32,
    pub factor: u32,
    pub delay_seconds: u32,
    pub leech: bool,
}
crate::target_abi::layout!(Review, ANKI_REVIEW_RESULT_T_SIZE, ANKI_REVIEW_RESULT_T_ALIGN,
    card => ANKI_REVIEW_RESULT_T_card,
    interval => ANKI_REVIEW_RESULT_T_interval,
    last_interval => ANKI_REVIEW_RESULT_T_last_interval,
    review_kind => ANKI_REVIEW_RESULT_T_review_kind,
    factor => ANKI_REVIEW_RESULT_T_factor,
    delay_seconds => ANKI_REVIEW_RESULT_T_delay_seconds,
    leech => ANKI_REVIEW_RESULT_T_leech,
);

fn rounded_days(interval: f32, minimum: u32, maximum: u32) -> u32 {
    (round(interval) as u32).max(1).max(minimum).min(maximum)
}

/// # Safety
/// Config must be writable and aligned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_schedule_defaults(config: *mut Config) {
    if !config.is_null() {
        // SAFETY: The caller supplies aligned writable configuration storage and null was excluded.
        unsafe { config.write(Config::default()) };
    }
}

/// # Safety
/// Non-null inputs must reference initialized objects, and output must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_schedule_review(
    config: *const Config,
    card: *const Card,
    time: *const Time,
    rating: c_uint,
    output: *mut Review,
) -> bool {
    let (Some(config), Some(card), Some(time)) =
        // SAFETY: Non-null input pointers reference initialized configuration, card and time values through review.
        (unsafe { (config.as_ref(), card.as_ref(), time.as_ref()) })
    else {
        return false;
    };
    if output.is_null() {
        return false;
    }
    let Some(result) = review(config, card, time, rating) else {
        return false;
    };
    // SAFETY: The output is checked and all input borrows have ended before writing the review.
    unsafe { output.write(result) };
    true
}

mod learning;
mod review;
pub use review::review;
