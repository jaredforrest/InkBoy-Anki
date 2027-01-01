//! Differential checks against the serial planner across five phases of
//! worker initialization, teardown and fallback, with the original RNG seed.
#[path = "support/empty_plan.rs"]
mod empty_plan;
use inkboy_core::{
    gray_plan::*,
    viewport::{CLASSIC, FILL, View},
};
use std::ptr;
#[path = "support/gray_parallel/completion.rs"]
mod completion;
#[path = "support/gray_parallel/history.rs"]
mod history;
#[path = "support/gray_parallel/layout.rs"]
mod layout;
#[path = "support/gray_parallel/operations.rs"]
mod operations;
#[path = "support/gray_parallel/random.rs"]
mod random;
#[path = "support/gray_parallel/retarget.rs"]
mod retarget;
const DIAGONAL: u32 = 0x8421;
const PIXELS: usize = 40000;
const DOSE: usize = 12;
const ADAPTIVE: Adaptive = Adaptive {
    history_mode: 3,
    weak_wl: 0,
    return_delta: [-1, 0, 0, 0, 0, 0],
    reverse_percent: [150, 0, 0, 0, 0, 0],
};
type Masks = [[u8; 5000]; 4];
struct Side {
    plan: Box<Plan>,
    history: Box<[History]>,
    masks: Masks,
}
impl Side {
    fn new() -> Self {
        let mut side = Self {
            // The C ABI permits the all-zero plan, including its null history.
            plan: empty_plan::new(),
            history: vec![History::default(); PIXELS].into_boxed_slice(),
            masks: [[0; 5000]; 4],
        };
        side.plan.history = side.history.as_mut_ptr();
        side
    }
    fn policy(&mut self, a: Adaptive, configured: bool) {
        self.plan.history_mode = u32::from(a.history_mode);
        self.plan.adaptive = a;
        self.plan.adaptive_configured = configured;
    }
}
struct Suite {
    old: Side,
    new: Side,
    binary: [u8; 5000],
    game: [u8; 10000],
    rng: u32,
    alternate: bool,
    force: bool,
    joined: u32,
}
impl Suite {
    fn reset(&mut self, variant: usize) {
        self.old = Side::new();
        self.new = Side::new();
        self.binary.fill(0);
        self.game.fill(255);
        self.config(variant)
    }
    fn compare(&self, step: usize) {
        let a = &self.old.plan;
        let b = &self.new.plan;
        assert!(a.pixel == b.pixel, "pixel step {step}");
        assert!(a.active == b.active, "active step {step}");
        assert!(a.previous_binary == b.previous_binary, "binary step {step}");
        assert!(a.previous_game == b.previous_game, "game step {step}");
        assert!(a.weak_wl == b.weak_wl, "weak step {step}");
        assert!(
            a.config == b.config && a.adaptive == b.adaptive,
            "policy step {step}"
        );
        let counters = |p: &Plan| {
            (
                p.pending,
                p.had_game,
                p.had_view,
                p.history_mode,
                p.history_returns,
                p.history_reversals,
                p.adaptive_configured,
            )
        };
        assert_eq!(counters(a), counters(b), "step {step}");
        let bytes = |p: &History| (p.origin, p.black_steps, p.white_steps);
        assert!(
            self.old
                .history
                .iter()
                .map(bytes)
                .eq(self.new.history.iter().map(bytes)),
            "history step {step}"
        );
    }
    fn run(&mut self, phase: usize) {
        self.attach(true);
        self.config(0);
        self.random_seed();
        self.compare(0);
        let routes = [
            (2, 0, true),
            (2, 0, false),
            (1, 0, false),
            (1, 3, false),
            (2, 3, false),
            (1, 2, true),
            (2, 1, true),
            (1, 2, false),
            (2, 1, false),
        ];
        for (i, (origin, via, complete)) in routes.into_iter().enumerate() {
            self.route(800 + i * 20, origin, via, complete)
        }
        self.completions();
        self.boundary(780);
        self.reset(0);
        self.random_seed();
        self.compare(899);
        for step in 1..=850 {
            self.vary_policy(step);
            self.action(step);
            self.compare(step)
        }
        self.sparse(5000 + phase * 1000);
        println!("equivalent phase {phase} across 850 deterministic operations (seed 0x91e10da5)");
    }
}
unsafe extern "C" {
    fn gray_plan_parallel_init() -> bool;
    fn gray_plan_parallel_deinit();
    fn gray_plan_parallel_active() -> bool;
}
fn init() {
    // SAFETY: The host owns worker initialization and checks activity before dispatch.
    unsafe { assert!(gray_plan_parallel_init() && gray_plan_parallel_active()) }
}
fn deinit() {
    // SAFETY: Teardown runs after the fixture's final worker join.
    unsafe {
        gray_plan_parallel_deinit();
        assert!(!gray_plan_parallel_active())
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut suite = Suite {
        old: Side::new(),
        new: Side::new(),
        binary: [0; 5000],
        game: [0; 10000],
        rng: 0x91e10da5,
        alternate: false,
        force: false,
        joined: 0,
    };
    suite.run(0);
    suite.layout(720);
    init();
    init();
    suite.run(1);
    suite.layout(740);
    assert!(suite.joined > 0);
    suite.retarget();
    suite.all_masks();
    suite.force = true;
    suite.completions();
    suite.boundary(3000);
    suite.force = false;
    suite.implicit_join();
    deinit();
    suite.run(2);
    for cycle in 0..20 {
        init();
        suite.boundary(2000 + cycle * 10);
        deinit();
        suite.boundary(2005 + cycle * 10);
    }
    init();
    suite.run(3);
    deinit();
    suite.run(4);
    0
}
