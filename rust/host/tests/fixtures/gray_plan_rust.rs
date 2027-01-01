//! Compare the upstream serial planner and production Rust after every phase.
#[path = "support/empty_plan.rs"]
mod empty_plan;
use inkboy_core::{
    gray_plan::*,
    viewport::{CLASSIC, FILL, View},
};
use std::ptr;
type Masks = [[u8; 5000]; 4];

unsafe extern "C" {
    fn reference_seed(plan: *mut Plan, binary: *const u8);
    fn reference_prepare_pair(
        plan: *mut Plan,
        binary: *const u8,
        game: *const u8,
        black: *mut u8,
        white: *mut u8,
        fb: *mut u8,
        fw: *mut u8,
        hold: u32,
    ) -> u32;
    fn reference_complete_pair(
        plan: *mut Plan,
        black: *const u8,
        white: *const u8,
        fb: *const u8,
        fw: *const u8,
    );
}

struct Planner {
    plan: Box<Plan>,
    history: Vec<History>,
    masks: Masks,
}
impl Planner {
    fn new() -> Self {
        // Plan is a repr(C) record of integer fields, bools and nullable pointers.
        let mut plan = empty_plan::new();
        let mut history = vec![History::default(); 40000];
        plan.history = history.as_mut_ptr();
        plan.config = DEFAULT_CONFIG;
        plan.adaptive = Adaptive {
            history_mode: 3,
            weak_wl: 1,
            return_delta: [-1, 0, 0, 0, -1, 0],
            reverse_percent: [150, 0, 0, 0, 0, 175],
        };
        plan.adaptive_configured = true;
        plan.history_mode = 3;
        Self {
            plan,
            history,
            masks: [[0; 5000]; 4],
        }
    }
    fn identical(&self, other: &Self) {
        let (a, b) = (&self.plan, &other.plan);
        assert_eq!(a.pixel, b.pixel);
        assert_eq!(a.active, b.active);
        assert_eq!(a.weak_wl, b.weak_wl);
        assert_eq!(a.previous_binary, b.previous_binary);
        assert_eq!(a.previous_game, b.previous_game);
        let fields = |h: &History| (h.origin, h.black_steps, h.white_steps);
        assert!(
            self.history
                .iter()
                .map(fields)
                .eq(other.history.iter().map(fields))
        );
        assert_eq!(a.pending, b.pending);
        assert_eq!(a.history_returns, b.history_returns);
        assert_eq!(a.history_reversals, b.history_reversals);
    }
    fn prepare(
        &mut self,
        reference: bool,
        binary: &[u8; 5000],
        image: *const u8,
        hold: u32,
    ) -> u32 {
        let [a, b, c, d] = &mut self.masks;
        let scans = inkboy_core::gray_doses::Scans {
            black: a.as_mut_ptr(),
            white: b.as_mut_ptr(),
            follow_black: c.as_mut_ptr(),
            follow_white: d.as_mut_ptr(),
        };
        // SAFETY: Each planner receives its own mutable state and disjoint full-size masks.
        unsafe {
            if reference {
                reference_prepare_pair(
                    &mut *self.plan,
                    binary.as_ptr(),
                    image,
                    scans.black,
                    scans.white,
                    scans.follow_black,
                    scans.follow_white,
                    hold,
                )
            } else {
                gray_plan_prepare_pair(&mut *self.plan, binary.as_ptr(), image, &scans, hold)
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut random = generator();
    let (mut a, mut b) = (Planner::new(), Planner::new());
    let mut binary = [0; 5000];
    let mut game = [0u8; 10000];
    // SAFETY: The reference state is exclusive and binary covers the complete seed frame.
    unsafe {
        reference_seed(&mut *a.plan, binary.as_ptr());
        gray_plan_seed(&mut *b.plan, binary.as_ptr())
    };
    a.identical(&b);
    let views = [
        CLASSIC,
        FILL,
        View {
            y: 0,
            height: 200,
            ..FILL
        },
    ];
    for frame in 0..240 {
        let phase = frame / 30;
        a.plan.view = views[phase % 3];
        b.plan.view = a.plan.view;
        if frame % 7 == 0 {
            binary.fill_with(|| random() as u8)
        }
        if frame % 5 == 0 {
            game.fill_with(|| random() as u8)
        }
        let image = if phase % 4 == 3 {
            ptr::null()
        } else {
            game.as_ptr()
        };
        let hold = 0x8421 | (random() & 0xffff);
        assert_eq!(
            a.prepare(true, &binary, image, hold),
            b.prepare(false, &binary, image, hold)
        );
        a.identical(&b);
        assert_eq!(a.masks, b.masks);
        if frame % 3 == 0 {
            for byte in a.masks.iter_mut().flatten() {
                *byte &= random() as u8;
            }
        }
        let [black, white, fb, fw] = a.masks.each_ref().map(|x| x.as_ptr());
        // SAFETY: These four input masks outlive the paired update and are distinct from plan storage.
        unsafe {
            reference_complete_pair(&mut *a.plan, black, white, fb, fw);
            gray_plan_complete_pair(&mut *b.plan, black, white, fb, fw);
        }
        a.identical(&b);
    }
    0
}

fn generator() -> impl FnMut() -> u32 {
    let mut state = 754621u32;
    move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    }
}
