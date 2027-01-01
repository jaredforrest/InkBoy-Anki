use super::*;

// Compare every defined field. Padding bytes in Plan are unspecified.
fn identical(a: &Plan, b: &Plan) {
    assert_eq!(a.pixel, b.pixel);
    assert_eq!(a.active, b.active);
    assert_eq!(a.previous_binary, b.previous_binary);
    assert_eq!(a.previous_game, b.previous_game);
    assert_eq!(a.pending, b.pending);
    assert!(a.config == b.config);
    assert_eq!(a.had_game, b.had_game);
    assert_eq!(a.view, b.view);
    assert_eq!(a.had_view, b.had_view);
    assert_eq!(a.history, b.history);
    assert_eq!(a.history_mode, b.history_mode);
    assert_eq!(a.history_returns, b.history_returns);
    assert_eq!(a.history_reversals, b.history_reversals);
    assert!(a.adaptive == b.adaptive);
    assert_eq!(a.adaptive_configured, b.adaptive_configured);
    assert_eq!(a.weak_wl, b.weak_wl);
}

impl Model {
    pub(super) fn mixed(&mut self) {
        self.seed();
        self.pattern(0xe4);
        self.drain();
        self.game.fill(0x1b);
        self.pair(0xe667);
        assert!(self.p.history.is_null());
        let mut copy = Box::<Plan>::new_uninit();
        // No owned allocations or history pointer in this plan.
        // SAFETY: The fresh allocation cannot alias the source and the checked plan owns no history.
        let mut copy = unsafe {
            ptr::copy_nonoverlapping(&*self.p, copy.as_mut_ptr(), 1);
            copy.assume_init()
        };
        for y in 28..172 {
            for x in 20..180 {
                let i = y * 200 + x;
                let pixel = self.p.pixel[i];
                let continued = remaining(pixel) > 1 && matches!(pixel >> 12 & 3, 0 | 3);
                assert_eq!(
                    (self.fb[i / 8] | self.fw[i / 8]) & (128 >> (i % 8)) != 0,
                    continued
                );
            }
        }
        // SAFETY: Both independent plans borrow the live model masks through the sequential comparisons.
        unsafe {
            gray_plan_complete(&mut *copy, self.b.as_ptr(), self.w.as_ptr());
            gray_plan_complete(&mut *copy, self.fb.as_ptr(), self.fw.as_ptr());
            gray_plan_complete_pair(
                &mut *self.p,
                self.b.as_ptr(),
                self.w.as_ptr(),
                self.fb.as_ptr(),
                self.fw.as_ptr(),
            );
        }
        identical(&self.p, &copy);
    }
    pub(super) fn interrupt(&mut self) {
        self.seed();
        self.target(0);
        while self.level() > 112 {
            self.deliver();
        }
        let estimate = (self.level() + 32) / 64;
        self.target(3);
        assert_eq!(self.source(), estimate);
    }
    pub(super) fn margins(&mut self) {
        self.binary = std::array::from_fn(|i| if i % 2 == 1 { 0x55 } else { 0xaa });
        self.seed();
        self.pattern(0xe4);
        self.masks();
        for y in 0..200 {
            for x in 0..200 {
                let i = y * 200 + x;
                let mask = 128 >> (i % 8);
                if (28..172).contains(&y) && (20..180).contains(&x) {
                    assert_eq!(self.p.pixel[i] >> 12 & 3, 3 - ((x - 20) % 4) as u16);
                } else {
                    assert_eq!((self.b[i / 8] | self.w[i / 8]) & mask, 0);
                }
            }
        }
        self.drain();
        for y in 28..172 {
            for x in 20..180 {
                assert_eq!(
                    self.p.pixel[y * 200 + x] as u8,
                    (3 - ((x - 20) % 4) as u8) * 64
                );
            }
        }
        self.binary.fill(255);
    }
    pub(super) fn reversal(&mut self) {
        self.seed();
        self.target(0);
        self.deliver();
        self.deliver();
        assert_eq!((self.level(), self.remaining()), (160, 10));
        self.target(3);
        assert_eq!((self.level(), self.remaining()), (160, 6));
        self.b.fill(0);
        self.w.fill(0);
        self.complete();
        assert_eq!((self.level(), self.remaining()), (160, 6));
        self.drain();
        assert_eq!(self.level(), 192);
    }
    pub(super) fn gain(&mut self) {
        let mut tuning = TUNING;
        assert!(valid(&tuning));
        tuning.dose[0][0] = 1;
        assert!(!valid(&tuning));
        tuning.dose[0][0] = 0;
        tuning.dose[0][1] = 0;
        assert!(!valid(&tuning));
        tuning.dose[0][1] = 4;
        tuning.retarget_gain = 0;
        self.p.config = tuning;
        self.seed();
        self.target(0);
        self.deliver();
        self.deliver();
        self.target(3);
        assert_eq!(self.remaining(), 3);
        self.drain();
        tuning.dose[3][1] = 1;
        self.p.config = tuning;
        self.target(1);
        assert_eq!(self.remaining(), 1);
        self.deliver();
        assert_eq!(self.level(), 64);
        self.p.config = TUNING;
        for n in 0..1000 {
            self.target(((n * 17 + n / 3) % 4) as u8);
            self.deliver();
            assert!(self.level() <= 192 && self.remaining() <= 12);
        }
        self.target(2);
        for _ in 0..12 {
            self.deliver();
        }
        assert_eq!((self.p.pending, self.level()), (0, 128));
    }
}
