use super::{Config, Context, Worker, run};
use core::{ffi::c_void, ptr};

pub(super) const ACTIVE: bool = cfg!(feature = "gray-host-threads");
#[unsafe(no_mangle)]
pub static mut gray_plan_parallel_host_init_fails: bool = false;

pub(super) struct State {
    thread: libc::pthread_t,
    started: bool,
}
pub(super) unsafe fn allocate() -> *mut Context {
    // SAFETY: The single test driver controls failure injection before it creates any workers.
    if unsafe { gray_plan_parallel_host_init_fails } {
        return ptr::null_mut();
    }
    // SAFETY: calloc supplies aligned storage and zero initializes flags, pointers and integer fields.
    unsafe { libc::calloc(1, size_of::<Context>()).cast() }
}
pub(super) unsafe fn free(ctx: *mut Context) {
    // SAFETY: The display owner joined all started threads and releases this calloc allocation once.
    unsafe { libc::free(ctx.cast()) }
}
pub(super) unsafe fn start(_: *mut Context, _: Config) -> bool {
    true
}
pub(super) unsafe fn can_complete(_: *mut Context, _: Config) -> bool {
    true
}
extern "C" fn worker(arg: *mut c_void) -> *mut c_void {
    // SAFETY: pthread_create received the pinned worker slot. Its row range stays exclusive until join.
    unsafe { run(arg.cast()) };
    ptr::null_mut()
}
pub(super) unsafe fn wake(w: *mut Worker) {
    // SAFETY: The worker slot outlives the thread. Only the owner accesses its pthread state.
    unsafe {
        (*w).state.started = ACTIVE
            && libc::pthread_create(&raw mut (*w).state.thread, ptr::null(), worker, w.cast()) == 0;
    }
}
pub(super) unsafe fn join(w: *mut Worker) {
    // SAFETY: Each successful create has one join. Without a thread the caller owns the entire worker.
    unsafe {
        if (*w).state.started {
            assert_eq!(libc::pthread_join((*w).state.thread, ptr::null_mut()), 0);
            (*w).state.started = false;
        } else {
            run(w);
        }
    }
}
