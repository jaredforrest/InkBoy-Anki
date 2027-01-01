//! This ABI is called by the single display owner. The caller keeps the plan
//! and masks live until synchronous return, or until join for async completion.
use super::{CONFIG, CONTEXT, Job, Plan, dispatch, gray_plan_parallel_complete_join, platform};
use crate::gray_plan::{
    gray_plan_complete, gray_plan_complete_pair, gray_plan_masks, gray_plan_prepare,
    gray_plan_prepare_pair, gray_plan_seed, gray_plan_target,
};

fn empty(plan: *mut Plan) -> Job {
    Job {
        plan,
        ..Job::default()
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gray_plan_parallel_seed(plan: *mut Plan, binary: *const u8) {
    // SAFETY: Join restores exclusive access to the plan before seeding from the caller’s binary frame.
    unsafe {
        gray_plan_parallel_complete_join();
        gray_plan_seed(plan, binary);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn gray_plan_parallel_target(
    plan: *mut Plan,
    binary: *const u8,
    game: *const u8,
) {
    // SAFETY: The display owner supplies a writable plan and live frame inputs for this synchronous dispatch.
    unsafe {
        if CONTEXT.is_null() {
            return gray_plan_target(plan, binary, game);
        }
        dispatch(Job {
            binary,
            game,
            do_target: true,
            ..empty(plan)
        });
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn gray_plan_parallel_masks(
    plan: *const Plan,
    black: *mut u8,
    white: *mut u8,
) -> u32 {
    // SAFETY: Mask-only jobs read the plan and write separate caller-provided black and white buffers.
    unsafe {
        if CONTEXT.is_null() {
            return gray_plan_masks(plan, black, white);
        }
        dispatch(Job {
            black_out: black,
            white_out: white,
            hold_mask: 0xffff,
            do_masks: true,
            ..empty(plan.cast_mut())
        })
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn gray_plan_parallel_prepare(
    plan: *mut Plan,
    binary: *const u8,
    game: *const u8,
    black: *mut u8,
    white: *mut u8,
) -> u32 {
    // SAFETY: The caller retains the plan, inputs and disjoint mask outputs until both halves return.
    unsafe {
        if CONTEXT.is_null() {
            return gray_plan_prepare(plan, binary, game, black, white);
        }
        dispatch(Job {
            binary,
            game,
            black_out: black,
            white_out: white,
            hold_mask: 0xffff,
            do_masks: true,
            do_target: true,
            ..empty(plan)
        })
    }
}

/// # Safety
/// The plan must be exclusive and idle. Retain the complete binary and optional
/// game frames and four disjoint writable 5000-byte masks until return.
pub unsafe fn gray_plan_parallel_prepare_pair(
    plan: *mut Plan,
    binary: *const u8,
    game: *const u8,
    scans: &crate::gray_doses::Scans,
    hold_mask: u32,
) -> u32 {
    // SAFETY: The display owner retains both output pairs and the input frames across synchronous preparation.
    unsafe {
        if CONTEXT.is_null() {
            return gray_plan_prepare_pair(plan, binary, game, scans, hold_mask);
        }
        dispatch(Job {
            binary,
            game,
            black_out: scans.black,
            white_out: scans.white,
            follow_black_out: scans.follow_black,
            follow_white_out: scans.follow_white,
            hold_mask,
            do_masks: true,
            do_target: true,
            ..empty(plan)
        })
    }
}

fn completion(
    plan: *mut Plan,
    black: *const u8,
    white: *const u8,
    fb: *const u8,
    fw: *const u8,
) -> Job {
    Job {
        black_in: black,
        white_in: white,
        follow_black_in: fb,
        follow_white_in: fw,
        do_complete: true,
        ..empty(plan)
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gray_plan_parallel_complete(
    plan: *mut Plan,
    black: *const u8,
    white: *const u8,
) {
    // SAFETY: The two masks remain readable and the plan writable through synchronous completion.
    unsafe {
        if CONTEXT.is_null() {
            return gray_plan_complete(plan, black, white);
        }
        dispatch(completion(
            plan,
            black,
            white,
            core::ptr::null(),
            core::ptr::null(),
        ));
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gray_plan_parallel_complete_pair(
    plan: *mut Plan,
    black: *const u8,
    white: *const u8,
    fb: *const u8,
    fw: *const u8,
) {
    // SAFETY: The caller supplies both mask pairs for the duration of this exclusive plan update.
    unsafe {
        if CONTEXT.is_null() {
            return gray_plan_complete_pair(plan, black, white, fb, fw);
        }
        dispatch(completion(plan, black, white, fb, fw));
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gray_plan_parallel_complete_begin(
    plan: *mut Plan,
    black: *const u8,
    white: *const u8,
    fb: *const u8,
    fw: *const u8,
) -> bool {
    // SAFETY: The display owner retains plan and masks until join. Prior workers finish before job replacement.
    unsafe {
        let ctx = CONTEXT;
        if ctx.is_null() || !platform::can_complete(ctx, CONFIG) {
            return false;
        }
        gray_plan_parallel_complete_join();
        (*ctx).job = completion(plan, black, white, fb, fw);
        (*ctx).pending = true;
        platform::wake(&raw mut (*ctx).first);
        platform::wake(&raw mut (*ctx).second);
    }
    true
}
