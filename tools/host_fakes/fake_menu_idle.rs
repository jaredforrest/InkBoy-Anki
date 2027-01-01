//! Single-threaded fake for one isolated host regression process.
unsafe extern "C" {
    static mut host_clock_us: i64;
}
#[unsafe(no_mangle)]
pub static mut fake_menu_idle_hook: Option<extern "C" fn() -> bool> = None;
#[unsafe(no_mangle)]
pub static mut fake_menu_idle_calls: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_menu_idle_last_deadline: i64 = 0;
#[unsafe(no_mangle)]
pub static mut fake_menu_idle_last_at: i64 = 0;
#[unsafe(no_mangle)]
pub extern "C" fn menu_idle_wait(deadline: i64) -> bool {
    // SAFETY: Only this loop advances the simulated clock and it copies the hook before dispatch.
    unsafe {
        fake_menu_idle_calls += 1;
        fake_menu_idle_last_deadline = deadline;
        fake_menu_idle_last_at = host_clock_us;
        if let Some(hook) = fake_menu_idle_hook {
            return hook();
        }
        if deadline != i64::MAX && deadline > host_clock_us {
            host_clock_us = deadline;
        }
    }
    true
}
