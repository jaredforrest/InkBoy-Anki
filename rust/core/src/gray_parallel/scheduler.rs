//! One display task owns the scheduler. Workers read the current job and
//! policy, write only their half of the plan and return separate counters.
//! No reference to the entire context may span the wake/join interval.
use super::{
    CLASSIC, Job, Plan, Policy, ResultRow, inkboy_gray_parallel_build, inkboy_gray_parallel_run,
};
use core::ptr;
mod api;
pub use api::gray_plan_parallel_prepare_pair;
#[cfg(target_arch = "xtensa")]
#[path = "scheduler/freertos.rs"]
mod platform;
#[cfg(not(target_arch = "xtensa"))]
#[path = "scheduler/host.rs"]
mod platform;
#[repr(C)]
#[derive(Clone, Copy)]
struct Config {
    stack_bytes: u32,
    split_priority: u32,
    split_core: i32,
    complete_priority: u32,
    complete_core: i32,
}
const DEFAULT: Config = Config {
    stack_bytes: 4096,
    split_priority: 5,
    split_core: 1,
    complete_priority: 19,
    complete_core: 0,
};
struct Context {
    policy: Policy,
    valid: bool,
    job: Job,
    first: Worker,
    second: Worker,
    pending: bool,
}
struct Worker {
    context: *mut Context,
    begin: u32,
    result: ResultRow,
    state: platform::State,
}
static mut CONTEXT: *mut Context = ptr::null_mut();
static mut CONFIG: Config = DEFAULT;
unsafe fn run(worker: *mut Worker) {
    // SAFETY: The pinned worker owns its 100 rows and result. Job and policy stay fixed through join.
    unsafe {
        let ctx = (*worker).context;
        let begin = (*worker).begin;
        inkboy_gray_parallel_run(
            &raw const (*ctx).policy,
            &raw const (*ctx).job,
            begin,
            begin + 100,
            &raw mut (*worker).result,
        );
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gray_plan_parallel_configure(config: *const Config) -> bool {
    // SAFETY: The sole display owner passes null or a readable configuration before scheduler startup.
    unsafe {
        if !CONTEXT.is_null() {
            return false;
        }
        CONFIG = config.as_ref().copied().unwrap_or(DEFAULT);
    }
    true
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gray_plan_parallel_init() -> bool {
    // SAFETY: Only the display owner initializes the context. Publication follows successful worker startup.
    unsafe {
        if !CONTEXT.is_null() {
            return true;
        }
        // Zero is valid for every field, including null worker handles.
        let ctx = platform::allocate();
        if ctx.is_null() {
            return false;
        }
        (*ctx).first.context = ctx;
        (*ctx).second.context = ctx;
        (*ctx).second.begin = 100;
        if !platform::start(ctx, CONFIG) {
            platform::free(ctx);
            return false;
        }
        CONTEXT = ctx;
    }
    true
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gray_plan_parallel_deinit() {
    // SAFETY: The display owner joins pending work before removing and freeing the one published context.
    unsafe {
        gray_plan_parallel_complete_join();
        let ctx = CONTEXT;
        CONTEXT = ptr::null_mut();
        if !ctx.is_null() {
            platform::free(ctx);
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gray_plan_parallel_active() -> bool {
    // SAFETY: Only the display task reads and replaces the global scheduler pointer.
    platform::ACTIVE && unsafe { !CONTEXT.is_null() }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gray_plan_parallel_acceleration_bytes() -> usize {
    // SAFETY: The owning task checks the pointer without borrowing live worker state.
    if unsafe { CONTEXT.is_null() } {
        0
    } else {
        size_of::<Context>()
    }
}
unsafe fn policy(ctx: *mut Context, plan: *const Plan) {
    // SAFETY: Dispatch joined prior readers. The current job supplies a live plan for this policy refresh.
    unsafe {
        let cached = &(*ctx).policy;
        if !(*ctx).valid
            || cached.config != (*plan).config
            || cached.adaptive != (*plan).adaptive
            || cached.adaptive_configured != (*plan).adaptive_configured
        {
            inkboy_gray_parallel_build(&raw mut (*ctx).policy, plan);
            (*ctx).valid = true;
        }
    }
}
unsafe fn apply(ctx: *mut Context) -> u32 {
    // SAFETY: Both workers finished. The display owner can merge their results into the still-live plan.
    unsafe {
        let job = &(*ctx).job;
        let (a, b) = (&(*ctx).first.result, &(*ctx).second.result);
        let p = job.plan;
        if job.do_target || job.do_complete {
            (*p).pending = (*p)
                .pending
                .wrapping_add_signed(a.pending_delta + b.pending_delta);
        }
        if job.do_target {
            (*p).history_returns = (*p).history_returns.wrapping_add(a.returns + b.returns);
            (*p).history_reversals = (*p)
                .history_reversals
                .wrapping_add(a.reversals + b.reversals);
            (*p).had_game = !job.game.is_null();
            if (*p).had_game {
                (*p).had_view = if (*p).view.width == 0 {
                    CLASSIC
                } else {
                    (*p).view
                };
            }
        }
        a.active_count + b.active_count
    }
}
unsafe fn dispatch(job: Job) -> u32 {
    // SAFETY: The caller checked CONTEXT. Each worker owns distinct rows until the synchronous join.
    unsafe {
        gray_plan_parallel_complete_join();
        let ctx = CONTEXT;
        if job.do_target {
            policy(ctx, job.plan);
        }
        (*ctx).job = job;
        platform::wake(&raw mut (*ctx).second);
        run(&raw mut (*ctx).first);
        platform::join(&raw mut (*ctx).second);
        apply(ctx)
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gray_plan_parallel_complete_join() {
    // SAFETY: Only the owner clears pending, after both workers relinquish the borrowed job buffers.
    unsafe {
        let ctx = CONTEXT;
        if ctx.is_null() || !(*ctx).pending {
            return;
        }
        platform::join(&raw mut (*ctx).first);
        platform::join(&raw mut (*ctx).second);
        (*ctx).pending = false;
        apply(ctx);
    }
}
