use super::{Adaptive, BLACK, DriveCounters, Handle, History, Plan, STATE, WHITE};

// Host fixtures inspect pending delivery state after a failed transport.
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_owner() -> Handle {
    STATE.try_lock().expect("serial fixture").owner
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_counters() -> *mut DriveCounters {
    STATE.try_lock().expect("serial fixture").drive
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_gray() -> *mut Plan {
    STATE.try_lock().expect("serial fixture").gray
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_hold_pending() -> bool {
    STATE.try_lock().expect("serial fixture").hold_pending
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_mask(is_white: bool) -> *const u8 {
    if is_white {
        WHITE.as_ptr()
    } else {
        BLACK.as_ptr()
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_set_prepared(cost: i64) {
    let mut s = STATE.try_lock().expect("serial fixture");
    s.prepared = true;
    s.scan_cost = cost;
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_cost() -> i64 {
    STATE.try_lock().expect("serial fixture").scan_cost
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_last_start() -> i64 {
    STATE.try_lock().expect("serial fixture").last_start
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_strength() -> u32 {
    STATE.try_lock().expect("serial fixture").applied_strength
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_adaptive() -> Adaptive {
    STATE.try_lock().expect("serial fixture").adaptive
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_history() -> *mut History {
    STATE.try_lock().expect("serial fixture").history
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_weak_buffers() -> *mut u8 {
    STATE.try_lock().expect("serial fixture").weak
}
