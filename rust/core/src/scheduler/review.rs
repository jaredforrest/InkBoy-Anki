use super::{Card, Config, DAY, Memory, Review, Time, fsrs, learning, round, rounded_days};

pub(super) struct ReviewPlan<'a> {
    pub(super) config: &'a Config,
    pub(super) card: &'a Card,
    pub(super) time: &'a Time,
    pub(super) rating: u32,
    pub(super) intervals: [f32; 4],
}

fn valid(config: &Config, card: &Card, time: &Time, rating: u32) -> Option<()> {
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

    Some(())
}
fn intervals(
    config: &Config,
    card: &Card,
    time: &Time,
    index: usize,
    result: &mut Review,
) -> Option<[f32; 4]> {
    let mut intervals = [0.0; 4];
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
    Some(intervals)
}
fn passed(plan: ReviewPlan<'_>, mut result: Review) -> Review {
    let ReviewPlan {
        config,
        card,
        time,
        rating,
        intervals,
    } = plan;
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
    let days = match rating {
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
    result
}
pub fn review(config: &Config, card: &Card, time: &Time, rating: u32) -> Option<Review> {
    valid(config, card, time, rating)?;
    let mut result = Review {
        card: *card,
        ..Review::default()
    };
    result.card.reps = result.card.reps.wrapping_add(1);
    result.card.has_memory = config.fsrs_enabled;
    let index = (rating - 1) as usize;
    let intervals = intervals(config, card, time, index, &mut result)?;
    let plan = ReviewPlan {
        config,
        card,
        time,
        rating,
        intervals,
    };
    if card.kind == 2 {
        result.review_kind = if time.elapsed_days < card.interval {
            3
        } else {
            1
        };
        result.last_interval = card.interval as i32;
        if rating >= 2 {
            return Some(passed(plan, result));
        }
        result.card.lapses = result.card.lapses.wrapping_add(1);
        result.card.ease = card.ease.saturating_sub(200).max(1300);
        let threshold = config.leech_threshold;
        result.leech = threshold != 0
            && result.card.lapses >= threshold
            && (result.card.lapses - threshold).is_multiple_of(threshold.div_ceil(2));
        result.card.interval = rounded_days(intervals[index], 1, config.maximum_interval);
    }
    Some(learning::learn(plan, result))
}
