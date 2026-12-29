use super::*;
const TUPLES: usize = 193 * 4 * 4 * 5 * 4;
const AREA: usize = 180 * 200;
fn policy(variant: usize) -> Adaptive {
    let mut a = ADAPTIVE;
    a.history_mode = (variant / 6 % 4) as u8;
    a.weak_wl = 1 + (variant % 2) as u8;
    for i in 0..6 {
        let k = i + variant;
        a.return_delta[i] = (k % 7) as i8 - 3;
        a.reverse_percent[i] = if k % 3 != 0 {
            (50 + 25 * (k % 7)) as u8
        } else {
            0
        };
    }
    let neutral = match variant / 2 % 3 {
        0 => 4,
        1 => {
            a.return_delta[4] = 2;
            a.reverse_percent[5] = 75;
            6
        }
        _ => 1,
    };
    a.return_delta[neutral..].fill(0);
    a.reverse_percent[neutral..].fill(0);
    assert!(a.history_mode <= 3 && a.weak_wl <= 2);
    assert!(a.return_delta.iter().all(|d| (-3..=3).contains(d)));
    assert!(
        a.reverse_percent
            .iter()
            .all(|&k| k == 0 || ((50..=200).contains(&k) && k % 25 == 0))
    );
    a
}
impl Suite {
    // Enumerate the full range of history decisions in the fill viewport.
    // Outside the game, random tuples exercise binary black/white targets.
    fn prime(&mut self, batch: usize) {
        for i in 0..PIXELS {
            let slot = if (2000..2000 + AREA).contains(&i) {
                batch * AREA + i - 2000
            } else {
                self.rand()
            };
            let id = (slot / 4) % TUPLES;
            let level = id % 193;
            let rest = id / 193;
            let remaining = [0, 1, 7, 12][rest % 4];
            let target = rest / 4 % 4;
            let origin = rest / 16 % 5;
            let code = rest / 80 % 4;
            let dose = if origin < 4 {
                self.old.plan.config.dose[origin][target]
            } else {
                3
            };
            let mut black = [0, dose, dose + 1, 255][code];
            let mut white = if code == 2 { dose } else { black };
            if (slot / 4 / TUPLES + i) & 1 != 0 {
                std::mem::swap(&mut black, &mut white)
            }
            self.pixel(i, level, remaining, target, (level + i) & 3);
            let h = History {
                origin: origin as u8,
                black_steps: black,
                white_steps: white,
            };
            self.old.history[i] = h;
            self.new.history[i] = h;
            if self.rand() & 1 != 0 {
                self.old.plan.weak_wl[i / 8] |= 128 >> (i % 8);
                self.new.plan.weak_wl[i / 8] |= 128 >> (i % 8);
            }
        }
    }
    pub(super) fn retarget(&mut self) {
        let mut routes = 0;
        for variant in 0..48 {
            for batch in 0..(TUPLES * 4).div_ceil(AREA) {
                self.reset(variant);
                self.adaptive(policy(variant), variant >= 24);
                self.game.fill(0x1b);
                for i in 0..5000 {
                    self.binary[i] = self.rand() as u8;
                    self.old.plan.previous_binary[i] = !self.binary[i];
                    self.new.plan.previous_binary[i] = !self.binary[i];
                }
                self.old.plan.view = FILL;
                self.new.plan.view = FILL;
                self.prime(batch);
                self.attach(variant % 2 != 0);
                let step = 4000 + variant * 16 + batch;
                self.prepare(step, true, Some(random::hold(batch + variant)));
                self.compare(step);
                routes += self.old.plan.history_returns + self.old.plan.history_reversals;
                self.complete(true);
                self.compare(step);
            }
        }
        assert_ne!(routes, 0);
        println!("exhaustive retarget: 48 policy variants");
    }
}
