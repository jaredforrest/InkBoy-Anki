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
    // SAFETY: The synchronous RTC transfer borrows the exact control register packet from encode.
    let error = unsafe { inkboy_clock_write(start.as_ptr(), start.len()) };
    if error != 0 {
        error
    } else {
        // SAFETY: The time packet remains live and its actual array length bounds the second write.
        unsafe { inkboy_clock_write(time.as_ptr(), time.len()) }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn clock_init() {
    // SAFETY: The system clock getter returns seconds by value and takes no pointers.
    let kept = unsafe { inkboy_clock_system_now() };
    // SAFETY: Startup owns RTC setup and requests a private bus before other devices initialize.
    let mut error = unsafe { inkboy_clock_open(false) };
    let mut control = 0;
    let mut regs = [0; 7];
    let mut rail = false;
    // SAFETY: The open device receives separate writable control and seven-byte time outputs.
    if error == 0 && unsafe { inkboy_clock_read(&mut control, regs.as_mut_ptr()) } != 0 {
        rail = true;
        // SAFETY: The startup owner still retains the open device during the power rail retry.
        unsafe {
            inkboy_clock_rail_retry();
        }
        // SAFETY: The same one-byte and seven-byte outputs remain exclusively available on retry.
        error = unsafe { inkboy_clock_read(&mut control, regs.as_mut_ptr()) };
    }
    if error != 0 {
        let valid = (PLAUSIBLE..=rtc::MAX_EPOCH).contains(&kept);
        VALID.store(valid, SeqCst);
        // SAFETY: The absence logger receives the SDK status and validity flag by value.
        unsafe {
            inkboy_clock_log_absent(error, valid);
        }
    } else if let Some(when) = rtc::decode(control, &regs) {
        // SAFETY: The decoded RTC value is passed by value and both calls complete synchronously.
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
        // SAFETY: The fallback epoch is in the supported clock range and passed by value.
        unsafe {
            inkboy_clock_system_set(when);
        }
        VALID.store(
            error == 0 || (PLAUSIBLE..=rtc::MAX_EPOCH).contains(&kept),
            SeqCst,
        );
        // SAFETY: The reset logger copies the register bytes, chosen epoch and write result.
        unsafe {
            inkboy_clock_log_reset(control, regs[0], when, error);
        }
    }
    // SAFETY: Startup retires its RTC device before switching off any temporary rail.
    unsafe {
        inkboy_clock_close();
        if rail {
            inkboy_clock_rail_off();
        }
    }
}
/// # Safety
/// A non-null destination must be aligned and writable for one i64.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn clock_now(seconds: *mut i64) -> bool {
    if seconds.is_null() || !VALID.load(SeqCst) {
        return false;
    }
    // SAFETY: The non-null destination is aligned and writable by the caller contract.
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
    // SAFETY: The checked scalar lies in the supported UTC range.
    unsafe {
        inkboy_clock_system_set(seconds);
    }
    VALID.store(true, SeqCst);
    // SAFETY: The clock owner requests reuse so a shared bus is retained on close.
    let mut error = unsafe { inkboy_clock_open(true) };
    let mut control = 0;
    let mut regs = [0; 7];
    if error == 0 {
        // SAFETY: A successful open precedes the control byte and seven-register calendar read.
        error = unsafe { inkboy_clock_read(&mut control, regs.as_mut_ptr()) };
    }
    if error == 0 {
        error = write(control, seconds);
    }
    // SAFETY: The clock owner closes its device after all synchronous transfers return.
    unsafe {
        inkboy_clock_close();
    }
    error == 0
}
