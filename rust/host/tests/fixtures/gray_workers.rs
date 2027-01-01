//! Lifecycle and allocation fallback on a host without background workers.
#[path = "support/empty_plan.rs"]
mod empty_plan;
use inkboy_core::gray_plan::{DEFAULT_CONFIG, Plan, gray_plan_prepare};
use std::ptr;
#[repr(C)]
struct Config {
    stack: u32,
    split_priority: u32,
    split_core: i32,
    complete_priority: u32,
    complete_core: i32,
}
unsafe extern "C" {
    static mut gray_plan_parallel_host_init_fails: bool;
    fn gray_plan_parallel_configure(config: *const Config) -> bool;
    fn gray_plan_parallel_init() -> bool;
    fn gray_plan_parallel_active() -> bool;
    fn gray_plan_parallel_acceleration_bytes() -> usize;
    fn gray_plan_parallel_deinit();
    fn gray_plan_parallel_prepare(
        plan: *mut Plan,
        binary: *const u8,
        game: *const u8,
        b: *mut u8,
        w: *mut u8,
    ) -> u32;
    fn gray_plan_parallel_complete_begin(
        plan: *mut Plan,
        b: *const u8,
        w: *const u8,
        fb: *const u8,
        fw: *const u8,
    ) -> bool;
}

fn plan() -> Box<Plan> {
    // Zero initializes the state including the null history pointer.
    let mut p = empty_plan::new();
    p.config = DEFAULT_CONFIG;
    p
}

fn fallback() {
    let (mut a, mut b) = (plan(), plan());
    let binary = [0x5a; 5000];
    let [mut ab, mut aw, mut bb, mut bw] = [[0; 5000]; 4];
    // SAFETY: The plan and output masks are separate live allocations for this fallback run.
    unsafe {
        let count = gray_plan_prepare(
            &mut *a,
            binary.as_ptr(),
            ptr::null(),
            ab.as_mut_ptr(),
            aw.as_mut_ptr(),
        );
        assert_eq!(
            gray_plan_parallel_prepare(
                &mut *b,
                binary.as_ptr(),
                ptr::null(),
                bb.as_mut_ptr(),
                bw.as_mut_ptr()
            ),
            count
        );
        assert_eq!((ab, aw), (bb, bw));
        assert_eq!(a.pixel, b.pixel);
        assert!(!gray_plan_parallel_complete_begin(
            &mut *b,
            bb.as_ptr(),
            bw.as_ptr(),
            ptr::null(),
            ptr::null()
        ));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let custom = Config {
        stack: 5120,
        split_priority: 6,
        split_core: 0,
        complete_priority: 12,
        complete_core: 1,
    };
    // SAFETY: The local worker configuration outlives the configure call and teardown follows completion.
    unsafe {
        assert!(gray_plan_parallel_configure(&custom));
        gray_plan_parallel_host_init_fails = true;
        assert!(!gray_plan_parallel_init());
        assert_eq!(gray_plan_parallel_acceleration_bytes(), 0);
        fallback();
        gray_plan_parallel_host_init_fails = false;
        assert!(gray_plan_parallel_init());
        assert!(!gray_plan_parallel_active());
        let size = gray_plan_parallel_acceleration_bytes();
        assert!(size > 0);
        assert!(!gray_plan_parallel_configure(ptr::null()));
        assert!(gray_plan_parallel_init());
        assert_eq!(gray_plan_parallel_acceleration_bytes(), size);
        gray_plan_parallel_deinit();
        gray_plan_parallel_deinit();
        assert_eq!(gray_plan_parallel_acceleration_bytes(), 0);
        assert!(gray_plan_parallel_configure(ptr::null()));
        fallback();
    }
    0
}
