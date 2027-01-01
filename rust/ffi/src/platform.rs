#[allow(dead_code, non_upper_case_globals)]
mod sdk {
    include!(env!("INKBOY_TARGET_ABI"));
}
#[cfg(feature = "gdem")]
mod darkness;
#[cfg(feature = "diagnostics")]
mod diagnostics;

// Layout and initializer are checked by the target compiler. Only the
// FreeRTOS port accesses this storage, including recursive acquisitions.
#[repr(C)]
struct Lock {
    owner: u32,
    count: u32,
}
static mut LOCK: Lock = Lock {
    owner: 0xb33fffff,
    count: 0,
};
unsafe extern "C" {
    fn xPortEnterCriticalTimeout(mux: *mut Lock, timeout: i32) -> i32;
    fn xPortEnterCriticalTimeoutCompliance(mux: *mut Lock, timeout: i32) -> i32;
    fn vPortExitCritical(mux: *mut Lock);
    fn vPortExitCriticalCompliance(mux: *mut Lock);
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_state_lock() {
    // SAFETY: Both SDK variants accept the same aligned static mux and an indefinite timeout.
    unsafe {
        if sdk::CHECK_CRITICAL == 1 {
            xPortEnterCriticalTimeoutCompliance(&raw mut LOCK, -1);
        } else {
            xPortEnterCriticalTimeout(&raw mut LOCK, -1);
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_state_unlock() {
    // SAFETY: The acquiring task releases the same static mux using the matching SDK variant.
    unsafe {
        if sdk::CHECK_CRITICAL == 1 {
            vPortExitCriticalCompliance(&raw mut LOCK);
        } else {
            vPortExitCritical(&raw mut LOCK);
        }
    }
}
mod clock;
#[cfg(feature = "panel-probe")]
mod probe;
#[cfg(all(
    feature = "app",
    not(feature = "panel-probe"),
    not(feature = "standalone-probe")
))]
mod startup;
mod wifi;
