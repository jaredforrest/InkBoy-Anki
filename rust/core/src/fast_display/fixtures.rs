use super::{Adaptive, BLACK, DriveCounters, Handle, History, Plan, STATE, State, WHITE};

fn fixture_state() -> crate::exclusive::Guard<'static, State> {
    match STATE.try_lock() {
        Some(guard) => guard,
        None => panic!("display fixture must run serially"),
    }
}

// Host fixtures inspect pending delivery state after a failed transport.
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_owner() -> Handle {
    fixture_state().owner
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_counters() -> *mut DriveCounters {
    fixture_state().drive
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_gray() -> *mut Plan {
    fixture_state().gray
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_hold_pending() -> bool {
    fixture_state().hold_pending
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
    let mut s = fixture_state();
    s.prepared = true;
    s.scan_cost = cost;
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_cost() -> i64 {
    fixture_state().scan_cost
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_last_start() -> i64 {
    fixture_state().last_start
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_strength() -> u32 {
    fixture_state().applied_strength
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_adaptive() -> Adaptive {
    fixture_state().adaptive
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_history() -> *mut History {
    fixture_state().history
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_weak_buffers() -> *mut u8 {
    fixture_state().weak
}
