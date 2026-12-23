//! Scheduling transitions for the offline reviewer.
use crate::fsrs::{self, Memory, WEIGHT_COUNT};
use core::ffi::c_uint;
const MAX_STEPS: usize = 32;
const DAY: u32 = 86400;

unsafe extern "C" {
    fn roundf(value: f32) -> f32;
}
fn round(value: f32) -> f32 {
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

fn step_index(count: usize, remaining: u32) -> usize {
    let remaining = (remaining % 1000) as usize;
    if count == 0 || remaining >= count {
        0
    } else {
        (count - remaining).min(count - 1)
    }
}

fn hard_step(steps: &[u32], index: usize) -> u32 {
    if index != 0 {
        return steps[index];
    }
    let delay = if steps.len() > 1 {
        (steps[0] + steps[1]) / 2
    } else {
        steps[0] + (steps[0] / 2).min(DAY)
    };
    if delay > DAY {
        (round(delay as f32 / DAY as f32) as u32) * DAY
    } else {
        delay
    }
}

fn learning_interval(time: &Time, seconds: u32) -> i32 {
    if seconds < time.seconds_until_rollover {
        -(seconds as i32)
    } else {
        ((seconds - time.seconds_until_rollover) / DAY + 1) as i32
    }
}

impl Review {
    fn learning(&mut self, time: &Time, relearn: bool, seconds: u32, remaining: u32) {
        self.card.kind = if relearn { 3 } else { 1 };
        self.card.remaining = remaining;
        self.interval = learning_interval(time, seconds);
        self.delay_seconds = seconds;
        if self.interval < 0 {
            self.card.queue = 1;
            self.card.due = time.now + i64::from(seconds);
        } else {
            self.card.queue = 3;
            self.card.due = i64::from(time.today.wrapping_add(self.interval as u32));
        }
    }

    fn days(&mut self, time: &Time, days: u32) {
        self.card.kind = 2;
        self.card.queue = 2;
        self.card.interval = days;
        self.card.due = i64::from(time.today.wrapping_add(days));
        self.card.remaining = 0;
        self.interval = days as i32;
        self.delay_seconds = 0;
    }
}

pub fn review(config: &Config, card: &Card, time: &Time, rating: u32) -> Option<Review> {
    if !(1..=4).contains(&rating)
        || !(0..=3).contains(&card.kind)
        || !(0..=3).contains(&card.queue)
        || !(1..=36500).contains(&config.maximum_interval)
        || !(1..=DAY).contains(&time.seconds_until_rollover)
        || time.now < 0
        || (config.fsrs_enabled && card.kind != 0 && !card.has_memory)
    {
        return None;
    }

    let learning = config
        .learning_steps
        .get(..config.learning_count as usize)?;
    let relearning = config
        .relearning_steps
        .get(..config.relearning_count as usize)?;
    if learning
        .iter()
        .chain(relearning)
        .any(|step| !(1..=365 * DAY).contains(step))
    {
        return None;
    }

    let mut result = Review {
        card: *card,
        ..Review::default()
    };
    result.card.reps = result.card.reps.wrapping_add(1);
    result.card.has_memory = config.fsrs_enabled;
    let mut intervals = [0.0; 4];
    let index = (rating - 1) as usize;
    if config.fsrs_enabled {
        for (i, interval) in intervals.iter_mut().enumerate() {
            let memory = fsrs::next(
                &config.weights,
                card.has_memory.then_some(card.memory),
                time.elapsed_days,
                i as u32 + 1,
            )?;
            *interval = fsrs::interval(&config.weights, memory, config.desired_retention)?;
            if i == index {
                result.card.memory = memory;
            }
        }
        result.factor = round((result.card.memory.difficulty - 1.0) * 1000.0 / 9.0 + 100.0) as u32;
    } else {
        result.card.memory = Memory::default();
        let current = card.interval.max(1) as f32;
        let elapsed = time.elapsed_days as f32;
        let late = 0.0_f32.max(elapsed - current);
        let ease = card.ease as f32 / 1000.0;
        intervals = match card.kind {
            3 => [current, current, current, current + 1.0],
            2 => [
                (config.minimum_lapse_interval as f32).max(current * config.lapse_multiplier),
                current * config.hard_multiplier * config.interval_multiplier,
                (current + late / 2.0) * ease * config.interval_multiplier,
                (current + late) * ease * config.easy_multiplier * config.interval_multiplier,
            ],
            _ => [
                config.graduating_good as f32,
                config.graduating_good as f32,
                config.graduating_good as f32,
                config.graduating_easy as f32,
            ],
        };
        result.factor = card.ease;
    }

    let mut days = rounded_days(intervals[index], 1, config.maximum_interval);
    if card.kind == 2 {
        result.review_kind = if time.elapsed_days < card.interval {
            3
        } else {
            1
        };
        result.last_interval = card.interval as i32;
        if rating >= 2 {
            let hard = rounded_days(
                intervals[1],
                if !config.fsrs_enabled && config.hard_multiplier > 1.0 {
                    card.interval.wrapping_add(1)
                } else {
                    1
                },
                config.maximum_interval,
            );
            let good = rounded_days(
                intervals[2],
                if !config.fsrs_enabled && config.hard_multiplier <= 1.0 {
                    card.interval.wrapping_add(1)
                } else {
                    hard + 1
                },
                config.maximum_interval,
            );
            days = match rating {
                2 => hard,
                3 => good,
                _ => rounded_days(intervals[3], good + 1, config.maximum_interval),
            };
            if rating == 2 {
                result.card.ease = card.ease.saturating_sub(150).max(1300);
            }
            if rating == 4 {
                result.card.ease = card.ease.wrapping_add(150);
            }
            result.days(time, days);
            if !config.fsrs_enabled {
                result.factor = result.card.ease;
            }
            return Some(result);
        }
        result.card.lapses = result.card.lapses.wrapping_add(1);
        result.card.ease = card.ease.saturating_sub(200).max(1300);
        let threshold = config.leech_threshold;
        result.leech = threshold != 0
            && result.card.lapses >= threshold
            && (result.card.lapses - threshold).is_multiple_of(threshold.div_ceil(2));
        result.card.interval = days;
    }

    let relearn = card.kind >= 2;
    let steps = if relearn { relearning } else { learning };
    let count = steps.len() as u32;
    let mut remaining = if card.kind == 0 || card.kind == 2 {
        count
    } else {
        card.remaining
    };
    let step = step_index(steps.len(), remaining);
    if card.kind != 2 {
        result.review_kind = if relearn { 2 } else { 0 };
        result.last_interval = if card.kind != 0 && count != 0 {
            learning_interval(time, steps[step])
        } else {
            0
        };
    }
    let mut delay = 0;
    if count != 0 && rating == 1 {
        delay = steps[0];
        remaining = count;
    } else if count != 0 && rating == 2 {
        delay = hard_step(steps, step);
    } else if count != 0 && rating == 3 && step + 1 < steps.len() {
        delay = steps[step + 1];
        remaining = count - step as u32 - 1;
    } else if count == 0
        && rating != 4
        && config.fsrs_enabled
        && config.allow_short_term
        && intervals[index] < 0.5
    {
        delay = ((intervals[index] * DAY as f32) as u32).max(1);
        remaining = 0;
    }
    if delay != 0 {
        if relearn && rating == 1 {
            result.card.interval = days;
        }
        result.learning(time, relearn, delay, remaining);
    } else {
        if rating == 4 && card.kind != 2 {
            let good = rounded_days(intervals[2], 1, config.maximum_interval);
            days = rounded_days(intervals[3], good + 1, config.maximum_interval);
        }
        if !relearn {
            result.card.ease = round(config.initial_ease * 1000.0) as u32;
        }
        result.days(time, days);
    }
    if !config.fsrs_enabled {
        result.factor = result.card.ease;
    }
    if result.leech && config.leech_suspend {
        result.card.queue = -1;
    }
    Some(result)
}

/// # Safety
/// Config must be writable and aligned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_schedule_defaults(config: *mut Config) {
    if !config.is_null() {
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
    unsafe { output.write(result) };
    true
}
