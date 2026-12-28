//! Calibrated transition budgets and delivered levels shared by both planners.
use super::{Adaptive, Config, MAX_DOSE, ROUTES};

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

#[cfg(test)]
mod tests {
    use super::super::DEFAULT_CONFIG;
    use super::*;

    fn check_transition(shade: usize, initial: usize, remaining: usize) {
        let goal = shade * 64;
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

    #[test]
    fn every_transition_moves_toward_target_and_finishes_exactly() {
        for shade in 0..4 {
            for initial in 0..193 {
                for remaining in 1..=MAX_DOSE {
                    check_transition(shade, initial, remaining);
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
