//! RTC recovery and system-time synchronisation; SDK I2C handles live in the firmware platform module.
use crate::rtc;
use core::sync::atomic::{AtomicBool, Ordering::SeqCst};
const PLAUSIBLE: i64 = 1704067200;
const FALLBACK: i64 = 1735689600;
static VALID: AtomicBool = AtomicBool::new(false);
unsafe extern "C" {
    fn inkboy_clock_open(reuse: bool) -> i32;
    fn inkboy_clock_close();
    fn inkboy_clock_read(control: *mut u8, time: *mut u8) -> i32;
    fn inkboy_clock_write(data: *const u8, size: usize) -> i32;
    fn inkboy_clock_rail_retry();
    fn inkboy_clock_rail_off();
    fn inkboy_clock_system_now() -> i64;
    fn inkboy_clock_system_set(seconds: i64);
    fn inkboy_clock_log_absent(error: i32, valid: bool);
    fn inkboy_clock_log_read(when: i64, rail: bool);
    fn inkboy_clock_log_reset(control: u8, seconds: u8, when: i64, error: i32);
}
fn write(control: u8, when: i64) -> i32 {
    let Some((start, time)) = rtc::encode(control, when) else {
        return 0x102;
    };
    let error = unsafe { inkboy_clock_write(start.as_ptr(), start.len()) };
    if error != 0 {
        error
    } else {
        unsafe { inkboy_clock_write(time.as_ptr(), time.len()) }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn clock_init() {
    let kept = unsafe { inkboy_clock_system_now() };
    let mut error = unsafe { inkboy_clock_open(false) };
    let mut control = 0;
    let mut regs = [0; 7];
    let mut rail = false;
    if error == 0 && unsafe { inkboy_clock_read(&mut control, regs.as_mut_ptr()) } != 0 {
        rail = true;
        unsafe {
            inkboy_clock_rail_retry();
        }
        error = unsafe { inkboy_clock_read(&mut control, regs.as_mut_ptr()) };
    }
    if error != 0 {
        let valid = (PLAUSIBLE..=rtc::MAX_EPOCH).contains(&kept);
        VALID.store(valid, SeqCst);
        unsafe {
            inkboy_clock_log_absent(error, valid);
        }
    } else if let Some(when) = rtc::decode(control, &regs) {
        unsafe {
            inkboy_clock_system_set(when);
            inkboy_clock_log_read(when, rail);
        }
        VALID.store(true, SeqCst);
    } else {
        let when = if (PLAUSIBLE..=rtc::MAX_EPOCH).contains(&kept) {
            kept
        } else {
            FALLBACK
        };
        error = write(control, when);
        unsafe {
            inkboy_clock_system_set(when);
        }
        VALID.store(
            error == 0 || (PLAUSIBLE..=rtc::MAX_EPOCH).contains(&kept),
            SeqCst,
        );
        unsafe {
            inkboy_clock_log_reset(control, regs[0], when, error);
        }
    }
    unsafe {
        inkboy_clock_close();
        if rail {
            inkboy_clock_rail_off();
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn clock_now(seconds: *mut i64) -> bool {
    if !VALID.load(SeqCst) {
        return false;
    }
    unsafe {
        seconds.write(inkboy_clock_system_now());
    }
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn clock_set_utc(seconds: i64) -> bool {
    if !(PLAUSIBLE..=rtc::MAX_EPOCH).contains(&seconds) {
        return false;
    }
    unsafe {
        inkboy_clock_system_set(seconds);
    }
    VALID.store(true, SeqCst);
    let mut error = unsafe { inkboy_clock_open(true) };
    let mut control = 0;
    let mut regs = [0; 7];
    if error == 0 {
        error = unsafe { inkboy_clock_read(&mut control, regs.as_mut_ptr()) };
    }
    if error == 0 {
        error = write(control, seconds);
    }
    unsafe {
        inkboy_clock_close();
    }
    error == 0
}
