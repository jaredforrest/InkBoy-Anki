use super::*;
const COMBINATIONS: usize = 193 * 4 * DOSE;
const COUNTS: [u8; 5] = [0, 128, 253, 254, 255];
impl Suite {
    pub(super) fn pixel(
        &mut self,
        i: usize,
        level: usize,
        remaining: usize,
        target: usize,
        source: usize,
    ) {
        let word = (level | (remaining << 8) | (target << 12) | (source << 14)) as u16;
        for side in [&mut self.old, &mut self.new] {
            side.plan.pixel[i] = word;
            if remaining != 0 {
                side.plan.active[i / 8] |= 128 >> (i % 8);
                side.plan.pending += 1
            }
        }
    }
    fn pattern(&mut self, pattern: usize, mask: usize) {
        for side in [&mut self.old, &mut self.new] {
            for (i, plane) in side.masks.iter_mut().enumerate() {
                plane.fill(if mask & (1 << i) != 0 { 255 } else { 0 });
            }
            side.plan.pending = 0;
            side.plan.active.fill(0);
        }
        for i in 0..PIXELS {
            let id = i % COMBINATIONS;
            let remaining = id % DOSE + 1;
            let target = id / DOSE % 4;
            let level = id / (DOSE * 4);
            self.pixel(
                i,
                level,
                remaining,
                target,
                (level + target + remaining) & 3,
            );
            let n = i / COMBINATIONS;
            let history = History {
                origin: (n % 5) as u8,
                black_steps: COUNTS[(n + pattern) % 5],
                white_steps: COUNTS[(n + pattern + 2) % 5],
            };
            self.old.history[i] = history;
            self.new.history[i] = history;
        }
    }
    pub(super) fn completions(&mut self) {
        // Every valid tuple in each single and paired waveform, including
        // contradictory mask combinations and saturated history counters.
        for (history, routes) in [(true, false), (true, true), (false, false)] {
            self.reset(0);
            self.attach(history);
            if routes {
                let mut a = ADAPTIVE;
                a.return_delta[5] = 1;
                for side in [&mut self.old, &mut self.new] {
                    side.plan.adaptive = a;
                    side.plan.adaptive_configured = true
                }
            }
            self.seed();
            for pattern in 0..20 {
                let pair = pattern >= 4;
                self.pattern(pattern, if pair { pattern - 4 } else { pattern });
                self.attach(history);
                self.complete(pair);
                self.compare(1000 + pattern);
            }
            println!("exhaustive completion: {COMBINATIONS} state tuples across 20 mask patterns");
        }
    }
    pub(super) fn all_masks(&mut self) {
        self.reset(0);
        for i in 0..PIXELS {
            let rest = i / (193 * 16);
            self.pixel(i, i % 193, (i / 193) % 16, rest & 3, rest >> 2)
        }
        for (i, mask) in [
            DIAGONAL,
            0xe667,
            0xffff,
            DIAGONAL | 0x5a5a,
            DIAGONAL | 0x2184,
        ]
        .into_iter()
        .enumerate()
        {
            self.prepare(4900 + i, false, Some(mask));
            self.masks(4910 + i);
            self.compare(4900 + i);
        }
    }
}
