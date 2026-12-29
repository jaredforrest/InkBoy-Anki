use super::*;
impl Suite {
    pub(super) fn route(&mut self, base: usize, origin: u8, via: u8, settle: bool) {
        const INDEX: usize = 28 * 200 + 20;
        self.reset(0);
        self.adaptive(
            Adaptive {
                history_mode: 3,
                weak_wl: 1,
                return_delta: [1; 6],
                reverse_percent: [150; 6],
            },
            true,
        );
        self.seed();
        self.target(true);
        self.set(CLASSIC, 20, 28, origin);
        self.target(true);
        while self.old.plan.pending != 0 {
            self.masks(799);
            self.complete(false);
        }
        self.compare(base);
        // Mark the row dirty even when the first shade equals its initial value.
        self.binary[INDEX / 8] |= 128 >> (INDEX % 8);
        self.set(CLASSIC, 20, 28, via);
        self.target(true);
        self.compare(base + 1);
        if settle {
            for i in 1..=DOSE + 1 {
                if self.old.plan.pixel[INDEX] & 0xf00 == 0 {
                    break;
                }
                self.deliver(base + 2 + i, true, None);
            }
            assert_eq!(self.old.plan.pixel[INDEX] & 0xf00, 0);
            self.set(CLASSIC, 20, 28, origin);
            self.target(true);
            self.compare(base + 12);
            assert_ne!(self.old.plan.history_returns, 0);
        } else {
            self.deliver(base + 2, true, None);
            self.set(CLASSIC, 20, 28, origin);
            self.target(true);
            self.compare(base + 3);
            assert_ne!(self.old.plan.history_reversals, 0);
        }
    }
    pub(super) fn boundary(&mut self, step: usize) {
        self.reset(step % 5);
        let mut a = ADAPTIVE;
        a.weak_wl = 1;
        a.return_delta.fill((step % 7) as i8 - 3);
        for i in 0..6 {
            a.reverse_percent[i] = (50 + 25 * ((step + i) % 7)) as u8
        }
        self.adaptive(a, true);
        self.seed();
        self.compare(step);
        // Last pixel in row 99 and first in row 100 straddle the worker split.
        self.binary[2499] |= 1;
        self.binary[2500] |= 128;
        let changes = [(20, 99, 3), (179, 99, 2), (20, 100, 1), (179, 100, 3)];
        for (x, y, v) in changes {
            self.set(CLASSIC, x, y, v)
        }
        self.prepare(step + 1, true, Some(DIAGONAL | 0x1080));
        self.complete(true);
        self.compare(step + 2);
        self.binary[2499] &= !1;
        self.binary[2500] &= !128;
        for (x, y, _) in changes {
            self.set(CLASSIC, x, y, 0)
        }
        self.prepare(step + 3, true, None);
        self.complete(false);
        self.compare(step + 4);
    }
}
