use super::{DeckConfig, Field, fields, proto_float, slice};

fn append(f: &Field, values: &mut [f32], count: &mut usize) -> Option<()> {
    if f.wire == 5 {
        let dst = values.get_mut(*count)?;
        // SAFETY: the field comes from the live settings blob and dst points inside the weight or step array.
        if !unsafe { proto_float(f, dst) } {
            return None;
        }
        *count += 1;
        return Some(());
    }
    if f.wire != 2 || !f.length.is_multiple_of(4) {
        return None;
    }
    // SAFETY: the length-delimited payload was bounded by the reader and lives throughout append.
    for bytes in unsafe { slice::from_raw_parts(f.bytes, f.length) }
        .as_chunks::<4>()
        .0
    {
        let value = f32::from_le_bytes(*bytes);
        if !value.is_finite() {
            return None;
        }
        *values.get_mut(*count)? = value;
        *count += 1;
    }
    Some(())
}
fn floating(f: &Field) -> Option<f32> {
    let mut value = 0.0;
    // SAFETY: the field is from the current callback. The decoder checks fixed32 before reading into value.
    unsafe { proto_float(f, &mut value) }.then_some(value)
}
unsafe extern "C" {
    fn logf(value: f32) -> f32;
}
fn integer(config: &mut DeckConfig, f: &Field) {
    match f.field {
        9 => config.new_per_day = f.integer as u32,
        10 => config.reviews_per_day = f.integer as u32,
        17 => config.scheduler.minimum_lapse_interval = f.integer as u32,
        18 => config.scheduler.graduating_good = f.integer as u32,
        19 => config.scheduler.graduating_easy = f.integer as u32,
        16 => config.scheduler.maximum_interval = f.integer as u32,
        21 => config.scheduler.leech_suspend = f.integer == 0,
        22 => config.scheduler.leech_threshold = f.integer as u32,
        24 => config.cap_answer_seconds = f.integer as u32,
        27 => config.bury_new = f.integer != 0,
        28 => config.bury_reviews = f.integer != 0,
        29 => config.bury_learning = f.integer != 0,
        _ => (),
    }
}
fn scalar(config: &mut DeckConfig, f: &Field) -> Option<()> {
    match f.field {
        11 => config.scheduler.initial_ease = floating(f)?,
        12 => config.scheduler.easy_multiplier = floating(f)?,
        13 => config.scheduler.hard_multiplier = floating(f)?,
        14 => config.scheduler.lapse_multiplier = floating(f)?,
        15 => config.scheduler.interval_multiplier = floating(f)?,
        37 => config.scheduler.desired_retention = floating(f)?,
        _ if f.wire == 0 => integer(config, f),
        _ => (),
    }
    Some(())
}
fn apply_weights(weights: &mut [f32; 21], w4: &[f32], w5: &[f32], w6: &[f32]) -> Option<()> {
    let (c4, c5, c6) = (w4.len(), w5.len(), w6.len());
    if c6 != 0 {
        if c6 != 21 {
            return None;
        }
        weights.copy_from_slice(w6);
    } else if c5 == 19 {
        weights[..19].copy_from_slice(w5);
        weights[19] = 0.;
        weights[20] = 0.5;
    } else if c4 == 17 {
        weights[..17].copy_from_slice(w4);
        weights[4] += weights[5] * 2.;
        // SAFETY: logf receives an f32 by value. The C math routine reports domain errors numerically.
        weights[5] = unsafe { logf(weights[5] * 3. + 1.) } / 3.;
        weights[6] += 0.5;
        weights[17..20].fill(0.);
        weights[20] = 0.5;
    } else if c4 != 0 || c5 != 0 {
        return None;
    }
    Some(())
}

pub(super) fn settings(bytes: &[u8], config: &mut DeckConfig) -> Option<()> {
    let mut learn = [0.; 32];
    let mut relearn = [0.; 32];
    let mut w4 = [0.; 17];
    let mut w5 = [0.; 19];
    let mut w6 = [0.; 21];
    let (mut lc, mut rc, mut c4, mut c5, mut c6) = (0, 0, 0, 0, 0);
    config.scheduler.leech_suspend = true;
    fields(bytes, |f| {
        match f.field {
            1 => append(f, &mut learn, &mut lc)?,
            2 => append(f, &mut relearn, &mut rc)?,
            3 => append(f, &mut w4, &mut c4)?,
            5 => append(f, &mut w5, &mut c5)?,
            6 => append(f, &mut w6, &mut c6)?,
            _ => scalar(config, f)?,
        };
        Some(())
    })?;
    apply_weights(
        &mut config.scheduler.weights,
        &w4[..c4],
        &w5[..c5],
        &w6[..c6],
    )?;
    apply_steps(config, &learn[..lc], &relearn[..rc])
}

fn apply_steps(config: &mut DeckConfig, learn: &[f32], relearn: &[f32]) -> Option<()> {
    config.scheduler.learning_count = learn.len() as u32;
    config.scheduler.relearning_count = relearn.len() as u32;
    for (steps, values) in [
        (&mut config.scheduler.learning_steps, learn),
        (&mut config.scheduler.relearning_steps, relearn),
    ] {
        for (step, value) in steps.iter_mut().zip(values) {
            if *value <= 0. || *value > 365. * 1440. {
                return None;
            }
            *step = (*value * 60.) as u32;
        }
    }
    (config.scheduler.desired_retention > 0.
        && config.scheduler.desired_retention < 1.
        && config.scheduler.maximum_interval > 0)
        .then_some(())
}
