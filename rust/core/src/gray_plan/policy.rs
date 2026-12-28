//! Adjust pulse budgets for interrupted transitions and returns to an earlier shade.
use super::{
    Adaptive, Config, History, MAX_DOSE, Plan, ROUTES, base_budget, gray_routes, level, pack,
    remaining, route, scaled_budgets, target,
};

pub(super) struct Policy {
    config: Config,
    adaptive: Adaptive,
    adaptive_configured: bool,
    history_mode: u32,
    pub(super) returns: u32,
    pub(super) reversals: u32,
    budget: [[u8; 4]; 193],
    scaled: [[u8; MAX_DOSE + 1]; ROUTES + 1],
}
impl Policy {
    pub(super) fn new(p: &Plan) -> Self {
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
    fn history_budget(
        &mut self,
        h: &History,
        pixel: u16,
        next: usize,
        base: usize,
        gray: bool,
    ) -> Option<usize> {
        let old = target(pixel);
        let steps = prior_steps(h, old, gray);
        let route = route(h.origin, old, next)?;
        if steps == 0 || (!self.adaptive_configured && route != 0) {
            return None;
        }
        if remaining(pixel) != 0 {
            return self.reversal_budget(route, base);
        }
        if self.history_mode & 1 == 0
            || level(pixel) != old * 64
            || steps != self.config.dose[h.origin as usize][old]
        {
            return None;
        }
        let delta = if self.adaptive_configured {
            self.adaptive.return_delta[route]
        } else {
            -1
        };
        if delta == 0 {
            return None;
        }
        self.returns += 1;
        Some((base as i32 + i32::from(delta)).clamp(1, MAX_DOSE as i32) as usize)
    }

    fn reversal_budget(&mut self, route: usize, base: usize) -> Option<usize> {
        if base == 0
            || self.history_mode & 2 == 0
            || (self.adaptive_configured && self.adaptive.reverse_percent[route] == 0)
        {
            return None;
        }
        self.reversals += 1;
        Some(usize::from(self.scaled[route + 1][base]))
    }

    pub(super) fn retarget(
        &mut self,
        pixel: u16,
        history: Option<&mut History>,
        next: usize,
    ) -> (u16, bool) {
        let l = level(pixel);
        let pending = remaining(pixel) != 0;
        let base = usize::from(self.budget[l][next]);
        let mut budget = if pending && base != 0 {
            usize::from(self.scaled[0][base])
        } else {
            base
        };
        if let Some(h) = history {
            let gray = self.adaptive_configured && gray_routes(&self.adaptive);
            budget = self
                .history_budget(h, pixel, next, base, gray)
                .unwrap_or(budget);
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
            && target(pixel) == 3
            && !pending
            && l == 192;
        (pack(l, budget, next, (l + 32) / 64), weak)
    }
}

fn prior_steps(h: &History, old: usize, gray: bool) -> u8 {
    match old {
        0 => h.black_steps,
        3 => h.white_steps,
        _ if gray && h.origin < 4 => {
            if old < usize::from(h.origin) {
                h.black_steps
            } else {
                h.white_steps
            }
        }
        _ => 0,
    }
}
