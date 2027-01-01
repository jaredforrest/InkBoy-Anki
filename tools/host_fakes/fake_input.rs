//! Single-threaded fake for one isolated host regression process.
unsafe extern "C" {
    static mut host_clock_us: i64;
}
#[unsafe(no_mangle)]
pub static mut fake_input_buttons: Option<extern "C" fn() -> u8> = None;
#[unsafe(no_mangle)]
pub static mut fake_input_boot_event: Option<extern "C" fn() -> u32> = None;
#[unsafe(no_mangle)]
pub static mut fake_input_connected: Option<extern "C" fn() -> bool> = None;
#[unsafe(no_mangle)]
pub static mut fake_input_controller_ready: bool = true;
#[unsafe(no_mangle)]
pub static mut fake_input_mapping_valid: bool = true;
#[unsafe(no_mangle)]
pub static mut fake_input_remaps: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_input_releases: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_input_waits: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_input_last_deadline: i64 = 0;
#[unsafe(no_mangle)]
pub static mut fake_input_last_wait_at: i64 = 0;
#[unsafe(no_mangle)]
pub static mut fake_input_wait_to_deadline: bool = false;
#[unsafe(no_mangle)]
pub extern "C" fn input_buttons() -> u8 {
    // SAFETY: Copy the button callback on its installing thread before dispatch.
    unsafe { fake_input_buttons }.map_or(0, |f| f())
}
#[unsafe(no_mangle)]
pub extern "C" fn input_hardware_event() -> u32 {
    // SAFETY: The boot callback is installed synchronously and no reference spans its call.
    unsafe { fake_input_boot_event }.map_or(0, |f| f())
}
#[unsafe(no_mangle)]
pub extern "C" fn input_start_hardware_watch() -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn input_load_mapping(_: u32) {}
#[unsafe(no_mangle)]
pub extern "C" fn input_mapping_valid() -> bool {
    // SAFETY: Only this scenario thread changes the mapping outcome.
    unsafe { fake_input_mapping_valid }
}
#[unsafe(no_mangle)]
pub extern "C" fn input_calibrate() -> bool {
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn input_remap() {
    // SAFETY: Remaps are counted by the single simulated input loop.
    unsafe { fake_input_remaps += 1 }
}
#[unsafe(no_mangle)]
pub extern "C" fn input_connected() -> bool {
    // SAFETY: The fixture thread copies the connectivity hook before invoking it.
    unsafe { fake_input_connected }.is_none_or(|f| f())
}
#[unsafe(no_mangle)]
pub extern "C" fn input_report_count() -> u32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn input_wait_controller() -> bool {
    // SAFETY: Read the readiness set synchronously by this input scenario.
    unsafe { fake_input_controller_ready }
}
#[unsafe(no_mangle)]
pub extern "C" fn input_wait_release() {
    // SAFETY: No concurrent input consumer updates this release count.
    unsafe { fake_input_releases += 1 }
}
#[unsafe(no_mangle)]
pub extern "C" fn input_clear_events() {
    input_hardware_event();
}
#[unsafe(no_mangle)]
pub extern "C" fn input_set_gameplay(_: bool) {}
#[unsafe(no_mangle)]
pub extern "C" fn input_sample_hardware() {}
#[unsafe(no_mangle)]
pub extern "C" fn input_wait(deadline: i64) {
    // SAFETY: The fixture owns the virtual clock and records the deadline before advancing it.
    unsafe {
        fake_input_waits += 1;
        fake_input_last_deadline = deadline;
        fake_input_last_wait_at = host_clock_us;
        let limit = if fake_input_wait_to_deadline {
            deadline
        } else {
            host_clock_us.saturating_add(10000)
        };
        if deadline > host_clock_us {
            host_clock_us = deadline.min(limit);
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn input_notify() {}
#[unsafe(no_mangle)]
pub extern "C" fn input_watch_wake() {}
#[unsafe(no_mangle)]
pub extern "C" fn input_board_idle() -> bool {
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn input_sleep_wakeup(_: bool) -> i32 {
    0
}
