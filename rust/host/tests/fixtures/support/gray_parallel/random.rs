use super::*;
pub(super) fn hold(step: usize) -> u32 {
    DIAGONAL | ((step as u32 * 0x1397) & 0xffff)
}
impl Suite {
    pub(super) fn rand(&mut self) -> usize {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng as usize
    }
    pub(super) fn random_seed(&mut self) {
        for i in 0..self.binary.len() {
            self.binary[i] = self.rand() as u8
        }
        for i in 0..self.game.len() {
            self.game[i] = self.rand() as u8
        }
        self.seed()
    }
    pub(super) fn config(&mut self, variant: usize) {
        let mut config = DEFAULT_CONFIG;
        config.retarget_gain = (variant % 5) as u8;
        config.scan_policy = (variant % 2) as u8;
        for s in 0..4 {
            for t in 0..4 {
                if s != t {
                    config.dose[s][t] = (1 + (variant * 7 + s * 3 + t * 5) % DOSE) as u8
                }
            }
        }
        self.old.plan.config = config;
        self.new.plan.config = config
    }
    pub(super) fn adaptive(&mut self, a: Adaptive, enabled: bool) {
        self.old.policy(a, enabled);
        self.new.policy(a, enabled)
    }
    pub(super) fn vary_policy(&mut self, step: usize) {
        if step % 73 == 0 {
            self.config(step / 73)
        }
        if step % 61 == 0 {
            let mut a = ADAPTIVE;
            a.history_mode = (step / 61 % 4) as u8;
            a.weak_wl = (step / 61 % 3) as u8;
            for r in 0..6 {
                a.return_delta[r] = (self.rand() % 7) as i8 - 3;
                a.reverse_percent[r] = (50 + 25 * (self.rand() % 7)) as u8;
            }
            self.adaptive(a, (step / 61) % 2 != 0)
        }
        match step % 151 {
            110 => self.attach(false),
            121 => self.attach(true),
            _ => {}
        }
    }
    fn mutate(&mut self, step: usize) {
        let n = if step % 31 == 0 {
            300
        } else {
            1 + self.rand() % 12
        };
        for _ in 0..n {
            let i = self.rand() % self.binary.len();
            self.binary[i] ^= 1 << (self.rand() % 8)
        }
        let n = if step % 29 == 0 { 250 } else { self.rand() % 9 };
        for _ in 0..n {
            let i = self.rand() % self.game.len();
            self.game[i] = self.rand() as u8
        }
    }
    pub(super) fn action(&mut self, step: usize) {
        self.mutate(step);
        let on = !matches!(step % 7, 0 | 1 | 5);
        let action = self.rand() % 8;
        if step % 127 == 0 || action == 0 {
            self.seed();
            return;
        }
        match action {
            1 => self.target(on),
            2 | 3 => {
                self.prepare(step, on, None);
                if action == 2 || step % 5 == 0 {
                    self.complete(false)
                }
            }
            4 | 5 => {
                self.prepare(step, on, Some(hold(step)));
                if action == 4 || step % 4 == 0 {
                    self.complete(true)
                }
            }
            _ => {
                self.masks(step);
                if action == 7 && step % 3 == 0 {
                    self.complete(false)
                }
            }
        }
    }
    fn sparse_delivery(&mut self, step: usize, pair: bool) {
        self.old.masks.fill([0x5a; 5000]);
        self.new.masks.fill([0xa5; 5000]);
        self.deliver(step, false, pair.then(|| hold(step)));
    }
    pub(super) fn sparse(&mut self, base: usize) {
        let bytes = [
            0, 1, 2, 3, 4, 2498, 2499, 2500, 2501, 2503, 2504, 4996, 4997, 4998, 4999, 1234,
        ];
        self.reset(base % 5);
        self.seed();
        for round in 0..2 * bytes.len() {
            let i = bytes[round % bytes.len()];
            self.binary[i] ^= 1 << (round % 8);
            if round % 3 == 0 {
                self.binary[(i + 7) % 5000] ^= 0x10
            }
            for settle in 0..DOSE + 3 {
                self.sparse_delivery(base + round * 20 + settle, (round + settle) % 2 == 1)
            }
            if round % 4 == 1 {
                self.binary[i] ^= 1 << (round % 8);
                self.sparse_delivery(base + round * 20 + 19, true)
            }
        }
        for i in 0..4 {
            self.sparse_delivery(base + 900 + i, i % 2 == 1)
        }
    }
}
