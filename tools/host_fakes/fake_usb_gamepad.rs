//! Single-threaded fake for one isolated host regression process.
use std::ffi::{c_char, c_void};
unsafe extern "C" {
    fn host_trace(format: *const c_char, ...);
}
type Event = Option<extern "C" fn(*mut c_void)>;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Config {
    report: Option<extern "C" fn(u8, *mut c_void)>,
    disconnected: Event,
    release_console: Event,
    restore_console: Event,
    ctx: *mut c_void,
}
thread_local! {
    static RUNNING: std::cell::Cell<Option<Config>> = const { std::cell::Cell::new(None) };
}

#[unsafe(no_mangle)]
pub static mut fake_usb_start_error: i32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_usb_stop_timeouts: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_usb_starts: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_usb_stops: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_usb_stop_hook: Option<extern "C" fn()> = None;
#[unsafe(no_mangle)]
pub extern "C" fn fake_usb_reset() {
    // SAFETY: Each isolated process resets its exported counters on the sole fixture thread.
    unsafe {
        fake_usb_start_error = 0;
        fake_usb_stop_timeouts = 0;
        fake_usb_starts = 0;
        fake_usb_stops = 0;
        RUNNING.set(None);
        fake_usb_stop_hook = None;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn usb_gamepad_start(requested: *const Config) -> i32 {
    // SAFETY: The caller provides a readable Config. Copy it before dispatching any synchronous callbacks.
    unsafe {
        host_trace(c"usb_start".as_ptr());
        fake_usb_starts += 1;
        if fake_usb_start_error != 0 {
            return fake_usb_start_error;
        }
        if !usb_gamepad_running() {
            RUNNING.set(Some(*requested));
            fake_usb_release_console();
        }
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn usb_gamepad_stop() -> i32 {
    // SAFETY: Only the fixture thread invokes the stop hook or edits the exported timeout and stop counters.
    unsafe {
        host_trace(c"usb_stop".as_ptr());
        fake_usb_stops += 1;
        if let Some(hook) = fake_usb_stop_hook {
            hook();
        }
        if fake_usb_stop_timeouts > 0 {
            fake_usb_stop_timeouts -= 1;
            return 0x107;
        }
        if let Some(config) = RUNNING.get() {
            RUNNING.set(None);
            if let Some(f) = config.disconnected {
                f(config.ctx)
            }
            if let Some(f) = config.restore_console {
                f(config.ctx)
            }
        }
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn usb_gamepad_running() -> bool {
    RUNNING.get().is_some()
}
#[unsafe(no_mangle)]
pub extern "C" fn fake_usb_report(mask: u8) {
    if let Some(config) = RUNNING.get() {
        let Some(report) = config.report else {
            panic!("missing USB report callback")
        };
        report(mask, config.ctx)
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn fake_usb_unplug() {
    if let Some(config) = RUNNING.get()
        && let Some(f) = config.disconnected
    {
        f(config.ctx)
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn fake_usb_release_console() {
    if let Some(config) = RUNNING.get()
        && let Some(f) = config.release_console
    {
        f(config.ctx)
    }
}
