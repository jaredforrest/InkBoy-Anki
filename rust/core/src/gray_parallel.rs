//! Parallel grayscale processing with disjoint row ranges and joined completion.
mod scheduler;
use crate::{
    gray_plan::{
        Adaptive, Config, History, MAX_DOSE, Plan, base_budget, delivered_level, gray_routes,
        route, scaled_budgets,
    },
    viewport::{CLASSIC, View},
};
use core::{ptr, slice};
pub use scheduler::gray_plan_parallel_prepare_pair;

mod budget;
mod completion;
mod pulses;
mod targeting;
use completion::complete_range;
use pulses::mask_range;
use targeting::target_range;

#[repr(C)]
pub struct Policy {
    config: Config,
    adaptive: Adaptive,
    adaptive_configured: bool,
    weak_enabled: bool,
    origin_targets: u32,
    budget: [[[u8; 4]; 193]; 2],
    scaled: [[u8; MAX_DOSE + 1]; 7],
}
crate::target_abi::layout!(Policy, TARGET_POLICY_T_SIZE, TARGET_POLICY_T_ALIGN,
    config => TARGET_POLICY_T_config,
    adaptive => TARGET_POLICY_T_adaptive,
    adaptive_configured => TARGET_POLICY_T_adaptive_configured,
    weak_enabled => TARGET_POLICY_T_weak_enabled,
    origin_targets => TARGET_POLICY_T_origin_targets,
    budget => TARGET_POLICY_T_budget,
    scaled => TARGET_POLICY_T_scaled,
);
#[repr(C)]
#[derive(Default)]
pub struct ResultRow {
    pending_delta: i32,
    returns: u32,
    reversals: u32,
    active_count: u32,
}
crate::target_abi::layout!(ResultRow, PARALLEL_RESULT_T_SIZE, PARALLEL_RESULT_T_ALIGN,
    pending_delta => PARALLEL_RESULT_T_pending_delta,
    returns => PARALLEL_RESULT_T_returns,
    reversals => PARALLEL_RESULT_T_reversals,
    active_count => PARALLEL_RESULT_T_active_count,
);
#[repr(C)]
#[derive(Default)]
pub struct Job {
    plan: *mut Plan,
    binary: *const u8,
    game: *const u8,
    follow_black_in: *const u8,
    follow_white_in: *const u8,
    black_out: *mut u8,
    white_out: *mut u8,
    follow_black_out: *mut u8,
    follow_white_out: *mut u8,
    black_in: *const u8,
    white_in: *const u8,
    hold_mask: u32,
    do_target: bool,
    do_masks: bool,
    do_complete: bool,
}
crate::target_abi::layout!(Job, PARALLEL_JOB_T_SIZE, PARALLEL_JOB_T_ALIGN,
    plan => PARALLEL_JOB_T_plan,
    binary => PARALLEL_JOB_T_binary,
    game => PARALLEL_JOB_T_game,
    follow_black_in => PARALLEL_JOB_T_follow_black_in,
    follow_white_in => PARALLEL_JOB_T_follow_white_in,
    black_out => PARALLEL_JOB_T_black_out,
    white_out => PARALLEL_JOB_T_white_out,
    follow_black_out => PARALLEL_JOB_T_follow_black_out,
    follow_white_out => PARALLEL_JOB_T_follow_white_out,
    black_in => PARALLEL_JOB_T_black_in,
    white_in => PARALLEL_JOB_T_white_in,
    hold_mask => PARALLEL_JOB_T_hold_mask,
    do_target => PARALLEL_JOB_T_do_target,
    do_masks => PARALLEL_JOB_T_do_masks,
    do_complete => PARALLEL_JOB_T_do_complete,
);
/// # Safety
/// policy is writable, plan is initialized with valid tuning and geometry, and no worker is using policy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_gray_parallel_build(policy: *mut Policy, plan: *const Plan) {
    // SAFETY: The caller retains an initialized plan while its scalar tuning fields are copied.
    let (config, adaptive, configured) = unsafe {
        (
            (*plan).config,
            (*plan).adaptive,
            (*plan).adaptive_configured,
        )
    };
    let mut value = Policy {
        config,
        adaptive,
        adaptive_configured: configured,
        weak_enabled: configured && adaptive.weak_wl != 0,
        origin_targets: if configured && gray_routes(&adaptive) {
            15
        } else {
            9
        },
        budget: [[[0; 4]; 193]; 2],
        scaled: [[0; MAX_DOSE + 1]; 7],
    };
    value.scaled = scaled_budgets(&config, &adaptive, configured);
    for level in 0..=192 {
        for shade in 0..4 {
            let base = usize::from(base_budget(&config, level, shade));
            value.budget[0][level][shade] = base as u8;
            value.budget[1][level][shade] = if base == 0 { 0 } else { value.scaled[0][base] };
        }
    }
    // SAFETY: The caller reserves the entire policy destination until this initialization finishes.
    unsafe {
        policy.write(value);
    }
}
/// # Safety
/// job is initialized with valid plan and buffer pointers; the assigned row range is within 0..200 and
/// disjoint from all concurrent workers. policy is initialized for target operations, and result is
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_gray_parallel_run(
    policy: *const Policy,
    job: *const Job,
    begin: u32,
    end: u32,
    result: *mut ResultRow,
) {
    // SAFETY: The job descriptor is initialized and immutable for the full worker invocation.
    let job = unsafe { &*job };
    let mut out = ResultRow::default();
    let (begin, end) = (begin as usize, end as usize);
    if job.do_target {
        // SAFETY: Target jobs provide an initialized policy and reserve the assigned rows exclusively.
        unsafe {
            target_range(&*policy, job, begin, end, &mut out);
        }
    }
    if job.do_masks {
        // SAFETY: The worker owns its mask rows and the caller retains the plan for reading.
        out.active_count = unsafe { mask_range(job, begin, end) };
    }
    if job.do_complete {
        // SAFETY: Completion has exclusive access to the specified plan rows and live input masks.
        unsafe {
            complete_range(job, begin, end, &mut out);
        }
    }
    // SAFETY: Each worker has a separate writable result slot.
    unsafe {
        result.write(out);
    }
}
