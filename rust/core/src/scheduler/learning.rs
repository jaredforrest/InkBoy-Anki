use super::review::ReviewPlan;
use super::{Card, DAY, Review, Time, round, rounded_days};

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

    pub(super) fn days(&mut self, time: &Time, days: u32) {
        self.card.kind = 2;
        self.card.queue = 2;
        self.card.interval = days;
        self.card.due = i64::from(time.today.wrapping_add(days));
        self.card.remaining = 0;
        self.interval = days as i32;
        self.delay_seconds = 0;
    }
}

fn delay(plan: &ReviewPlan<'_>, steps: &[u32], step: usize, mut remaining: u32) -> (u32, u32) {
    let count = steps.len() as u32;
    let rating = plan.rating;
    let interval = plan.intervals[(rating - 1) as usize];
    let config = plan.config;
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
        && interval < 0.5
    {
        delay = ((interval * DAY as f32) as u32).max(1);
        remaining = 0;
    }
    (delay, remaining)
}
pub(super) fn learn(plan: ReviewPlan<'_>, mut result: Review) -> Review {
    let ReviewPlan {
        config,
        card,
        time,
        rating,
        intervals,
    } = plan;
    let index = (rating - 1) as usize;
    let mut days = rounded_days(intervals[index], 1, config.maximum_interval);
    let learning = &config.learning_steps[..config.learning_count as usize];
    let relearning = &config.relearning_steps[..config.relearning_count as usize];
    let relearn = card.kind >= 2;
    let steps = if relearn { relearning } else { learning };
    let count = steps.len() as u32;
    let remaining = if card.kind == 0 || card.kind == 2 {
        count
    } else {
        card.remaining
    };
    let step = step_index(steps.len(), remaining);
    set_previous_interval(&mut result, card, time, steps, step);
    let (delay, remaining) = delay(&plan, steps, step, remaining);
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
    result
}

fn set_previous_interval(
    result: &mut Review,
    card: &Card,
    time: &Time,
    steps: &[u32],
    step: usize,
) {
    if card.kind != 2 {
        result.review_kind = if card.kind >= 2 { 2 } else { 0 };
        result.last_interval = if card.kind != 0 && !steps.is_empty() {
            learning_interval(time, steps[step])
        } else {
            0
        };
    }
}
