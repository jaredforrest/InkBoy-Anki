#[path = "empty_plan.rs"]
mod empty_plan;
use super::*;
#[path = "gray_targets.rs"]
mod targets;
type Mask = [u8; 5000];
struct Model {
    p: Box<Plan>,
    binary: Mask,
    game: [u8; 5760],
    b: Mask,
    w: Mask,
    fb: Mask,
    fw: Mask,
}
impl Model {
    fn seed(&mut self) {
        // SAFETY: The seed borrows the model's complete binary plane independently of the plan.
        unsafe { gray_plan_seed(&mut *self.p, self.binary.as_ptr()) }
    }
    fn pattern(&mut self, value: u8) {
        self.game.fill(value);
        // SAFETY: Both model frames remain live and separate from the writable target state.
        unsafe { gray_plan_target(&mut *self.p, self.binary.as_ptr(), self.game.as_ptr()) }
    }
    fn target(&mut self, shade: u8) {
        self.pattern((3 - shade) * 85)
    }
    fn level(&self) -> u8 {
        self.p.pixel[FIRST] as u8
    }
    fn remaining(&self) -> u8 {
        remaining(self.p.pixel[FIRST])
    }
    fn source(&self) -> u8 {
        (self.p.pixel[FIRST] >> 14) as u8
    }
    fn masks(&mut self) -> u32 {
        // SAFETY: The model owns distinct full-size black and white outputs.
        unsafe { gray_plan_masks(&*self.p, self.b.as_mut_ptr(), self.w.as_mut_ptr()) }
    }
    fn pair(&mut self, hold: u32) -> u32 {
        // SAFETY: Both mask pairs are separate from the plan and live through preparation.
        unsafe {
            gray_plan_prepare_pair(
                &mut *self.p,
                self.binary.as_ptr(),
                self.game.as_ptr(),
                &inkboy_core::gray_doses::Scans {
                    black: self.b.as_mut_ptr(),
                    white: self.w.as_mut_ptr(),
                    follow_black: self.fb.as_mut_ptr(),
                    follow_white: self.fw.as_mut_ptr(),
                },
                hold,
            )
        }
    }
    fn complete(&mut self) {
        // SAFETY: The current mask pair is initialized and distinct from the plan being advanced.
        unsafe { gray_plan_complete(&mut *self.p, self.b.as_ptr(), self.w.as_ptr()) }
    }
    fn deliver(&mut self) {
        self.masks();
        let [mut b, mut w] = [[0; 5000]; 2];
        // SAFETY: Model-owned output planes are writable for the whole single-frame preparation.
        let count = unsafe {
            gray_plan_prepare(
                &mut *self.p,
                self.binary.as_ptr(),
                self.game.as_ptr(),
                b.as_mut_ptr(),
                w.as_mut_ptr(),
            )
        };
        assert_eq!(count, self.p.pending);
        assert_eq!(self.b, b);
        assert_eq!(self.w, w);
        self.complete();
    }
    fn drain(&mut self) {
        while self.p.pending != 0 {
            self.deliver();
        }
    }
    fn settled(&mut self) {
        let expected = [[0, 4, 8, 12], [8, 0, 4, 12], [8, 2, 0, 12], [12, 3, 2, 0]];
        for src in 0..4 {
            for dst in 0..4 {
                self.seed();
                self.target(src);
                self.drain();
                assert_eq!(self.level(), src * 64);
                self.target(dst);
                let count = expected[src as usize][dst as usize];
                assert_eq!(self.remaining(), count);
                for n in 0..count {
                    self.target(dst);
                    assert_eq!(self.remaining(), count - n);
                    assert_eq!(self.masks(), 23040);
                    for i in [0, 4999] {
                        assert_eq!((self.b[i], self.w[i]), (0, 0));
                    }
                    self.complete();
                }
                assert_eq!((self.p.pending, self.level()), (0, dst * 64));
                assert_eq!(self.masks(), 0);
            }
        }
    }
    fn follow(&mut self) {
        for src in 0..4 {
            for dst in 0..4 {
                self.seed();
                self.target(src);
                self.drain();
                self.target(dst);
                let left = self.remaining();
                if src != dst {
                    assert_eq!(self.source(), src);
                }
                assert_eq!(self.pair(0xffff), if src == dst { 0 } else { 23040 });
                assert_eq!(self.fb, [0; 5000]);
                assert_eq!(self.fw, [0; 5000]);
                let mask = if src == dst {
                    0xffff
                } else {
                    0xffff ^ (1 << (src * 4 + dst))
                };
                self.pair(mask);
                for i in 0..5000 {
                    assert_eq!(self.fb[i], if left > 1 { self.b[i] } else { 0 });
                    assert_eq!(self.fw[i], if left > 1 { self.w[i] } else { 0 });
                }
                if left != 0 {
                    self.complete();
                    assert_eq!((self.source(), self.remaining()), (src, left - 1));
                    // SAFETY: The follow-up pair remains live until the plan consumes it.
                    unsafe { gray_plan_complete(&mut *self.p, self.fb.as_ptr(), self.fw.as_ptr()) };
                    assert_eq!(self.remaining(), left.saturating_sub(2));
                }
            }
        }
    }
}
pub(super) fn run() {
    let mut p = empty_plan::new();
    p.config = TUNING;
    let mut m = Model {
        p,
        binary: [255; 5000],
        game: [0; 5760],
        b: [0; 5000],
        w: [0; 5000],
        fb: [0; 5000],
        fw: [0; 5000],
    };
    m.settled();
    m.follow();
    m.mixed();
    m.interrupt();
    m.margins();
    m.reversal();
    m.gain();
}
