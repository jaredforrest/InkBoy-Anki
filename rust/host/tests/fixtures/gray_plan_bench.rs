//! Both comparison runs share this stimulus and use sequential row dispatch.
#[path = "support/empty_plan.rs"]
mod empty_plan;
use inkboy_core::gray_plan::{Adaptive, DEFAULT_CONFIG, History, Plan};
use inkboy_core::{gray_doses::Scans, gray_parallel::gray_plan_parallel_prepare_pair};
use std::{
    ffi::{CStr, c_char},
    ptr,
    time::Instant,
};
type Prepare = unsafe fn(*mut Plan, *const u8, *const u8, &Scans, u32) -> u32;
type Complete = unsafe extern "C" fn(*mut Plan, *const u8, *const u8, *const u8, *const u8);

struct Planner {
    init: unsafe extern "C" fn() -> bool,
    seed: unsafe extern "C" fn(*mut Plan, *const u8),
    target: unsafe extern "C" fn(*mut Plan, *const u8, *const u8),
    prepare: Prepare,
    complete: Complete,
    deinit: unsafe extern "C" fn(),
}
unsafe extern "C" {
    fn old_init() -> bool;
    fn old_seed(p: *mut Plan, binary: *const u8);
    fn old_target(p: *mut Plan, binary: *const u8, game: *const u8);
    fn old_prepare_pair(
        p: *mut Plan,
        binary: *const u8,
        game: *const u8,
        b: *mut u8,
        w: *mut u8,
        fb: *mut u8,
        fw: *mut u8,
        hold: u32,
    ) -> u32;
    fn old_complete_pair(p: *mut Plan, b: *const u8, w: *const u8, fb: *const u8, fw: *const u8);
    fn old_deinit();
}
unsafe fn old_prepare(
    p: *mut Plan,
    binary: *const u8,
    game: *const u8,
    scans: &Scans,
    hold: u32,
) -> u32 {
    // SAFETY: The benchmark supplies four live, independent masks for this synchronous call.
    unsafe {
        old_prepare_pair(
            p,
            binary,
            game,
            scans.black,
            scans.white,
            scans.follow_black,
            scans.follow_white,
            hold,
        )
    }
}
const OLD: Planner = Planner {
    init: old_init,
    seed: old_seed,
    target: old_target,
    prepare: old_prepare,
    complete: old_complete_pair,
    deinit: old_deinit,
};
unsafe extern "C" {
    fn gray_plan_parallel_init() -> bool;
    fn gray_plan_parallel_seed(p: *mut Plan, binary: *const u8);
    fn gray_plan_parallel_target(p: *mut Plan, binary: *const u8, game: *const u8);
    fn gray_plan_parallel_complete_pair(
        p: *mut Plan,
        b: *const u8,
        w: *const u8,
        fb: *const u8,
        fw: *const u8,
    );
    fn gray_plan_parallel_deinit();
}
const RUST: Planner = Planner {
    init: gray_plan_parallel_init,
    seed: gray_plan_parallel_seed,
    target: gray_plan_parallel_target,
    prepare: gray_plan_parallel_prepare_pair,
    complete: gray_plan_parallel_complete_pair,
    deinit: gray_plan_parallel_deinit,
};
struct Random(u32);
impl Random {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    fn update(&mut self, image: &mut [u8; 10000], edits: usize) {
        if edits == 0 {
            image.copy_within(40.., 0);
            image[9960..].fill_with(|| self.next() as u8);
        } else {
            for _ in 0..edits {
                let i = self.next() as usize % image.len();
                image[i] = self.next() as u8;
            }
        }
    }
}
fn run(api: &Planner, rng: &mut Random, name: &str, edits: usize, history_enabled: bool) {
    // All zeroes are valid for the integer fields, flags and raw pointers.
    let mut plan = empty_plan::new();
    let mut history = vec![History::default(); 40000];
    plan.config = DEFAULT_CONFIG;
    plan.adaptive = Adaptive {
        history_mode: 3,
        weak_wl: 0,
        return_delta: [-1, 0, 0, 0, 0, 0],
        reverse_percent: [150, 0, 0, 0, 0, 0],
    };
    plan.adaptive_configured = true;
    plan.history = if history_enabled {
        history.as_mut_ptr()
    } else {
        ptr::null_mut()
    };
    plan.history_mode = if history_enabled { 3 } else { 0 };
    let binary = [0; 5000];
    let mut game = [0u8; 10000];
    game.fill_with(|| (rng.next() & rng.next()) as u8);
    let [mut b, mut w, mut fb, mut fw] = [[0u8; 5000]; 4];
    // SAFETY: The plan owns stable backing history and binary covers the seed frame.
    unsafe { (api.seed)(&mut *plan, binary.as_ptr()) };
    let mut times = [0.0; 3];
    for _ in 0..600 {
        rng.update(&mut game, edits);
        let start = Instant::now();
        // SAFETY: The input frames remain live and disjoint from the mutable plan during targeting.
        unsafe { (api.target)(&mut *plan, binary.as_ptr(), game.as_ptr()) };
        times[0] += start.elapsed().as_secs_f64();
        let start = Instant::now();
        // SAFETY: All four mask arrays have separate storage and survive the paired preparation.
        unsafe {
            (api.prepare)(
                &mut *plan,
                binary.as_ptr(),
                game.as_ptr(),
                &Scans {
                    black: b.as_mut_ptr(),
                    white: w.as_mut_ptr(),
                    follow_black: fb.as_mut_ptr(),
                    follow_white: fw.as_mut_ptr(),
                },
                0xe667,
            )
        };
        times[1] += start.elapsed().as_secs_f64();
        let start = Instant::now();
        // SAFETY: The same initialized masks remain live through synchronous completion.
        unsafe { (api.complete)(&mut *plan, b.as_ptr(), w.as_ptr(), fb.as_ptr(), fw.as_ptr()) };
        times[2] += start.elapsed().as_secs_f64();
    }
    let [target, masks, completion] = times.map(|seconds| seconds * 1e6 / 600.0);
    println!("{name} {target:.1} {masks:.1} {completion:.1}");
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    assert_eq!(argc, 2);
    // SAFETY: The checked argument vector contains the terminated planner selector.
    let api = match unsafe { CStr::from_ptr(*argv.add(1)) }.to_bytes() {
        b"old" => OLD,
        b"rust" => RUST,
        _ => return 2,
    };
    let mut rng = Random(0x1234567);
    assert!(unsafe { (api.init)() });
    for (name, edits) in [
        ("static_sprite", 6),
        ("busy", 150),
        ("dense", 1650),
        ("scrolling", 0),
        ("dense_nohist", 1650),
    ] {
        run(&api, &mut rng, name, edits, name != "dense_nohist");
    }
    // SAFETY: The selected planner has finished all benchmark runs before teardown.
    unsafe { (api.deinit)() };
    0
}
