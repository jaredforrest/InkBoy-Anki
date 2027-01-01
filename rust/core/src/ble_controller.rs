//! BLE gamepad lifecycle and report handling, independent of ESP-IDF event unions.
use crate::device_status::esp_timer_get_time;
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::SeqCst},
};
static CONNECTED: AtomicBool = AtomicBool::new(false);
static STOPPING: AtomicBool = AtomicBool::new(false);
static TASK_RUNNING: AtomicBool = AtomicBool::new(false);
static STACK_READY: AtomicBool = AtomicBool::new(false);
static RAW: AtomicU32 = AtomicU32::new(0);
static LAST_REPORT: AtomicU32 = AtomicU32::new(0);
static REPORTS: AtomicU32 = AtomicU32::new(0);
static DEVICE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
const TIMEOUT: i32 = 0x107;
unsafe extern "C" {
    fn inkboy_ble_scan_connect() -> *mut c_void;
    fn inkboy_ble_delay(ms: u32);
    fn inkboy_ble_init_stack() -> i32;
    fn inkboy_ble_spawn() -> bool;
    fn inkboy_ble_close(device: *mut c_void) -> i32;
    fn inkboy_ble_log_buttons(buttons: u8);
}
fn now_ms() -> u32 {
    (esp_timer_get_time() / 1000) as u32
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_ble_open(status: i32) {
    RAW.store(0, SeqCst);
    LAST_REPORT.store(now_ms(), SeqCst);
    CONNECTED.store(status == 0, SeqCst);
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_ble_input(report: u32, data: *const u8, length: usize) {
    if report != 3 || length < 2 || data.is_null() {
        return;
    }
    // SAFETY: The HID caller retains the non-null payload through this callback. At least two bytes are present.
    let buttons = unsafe { *data };
    let previous = RAW.swap(u32::from(buttons), SeqCst);
    LAST_REPORT.store(now_ms(), SeqCst);
    REPORTS.fetch_add(1, SeqCst);
    if previous != u32::from(buttons) {
        // SAFETY: The log bridge receives a copied scalar and never sees the transient HID buffer.
        unsafe {
            inkboy_ble_log_buttons(buttons);
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_ble_closed() {
    RAW.store(0, SeqCst);
    CONNECTED.store(false, SeqCst);
    DEVICE.store(ptr::null_mut(), SeqCst);
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_ble_stopping() -> bool {
    STOPPING.load(SeqCst)
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_ble_connect_task() {
    while !inkboy_ble_stopping() {
        if !CONNECTED.load(SeqCst) {
            // SAFETY: The sole connector task owns scan state after successful stack startup.
            let opened = unsafe { inkboy_ble_scan_connect() };
            if !opened.is_null() {
                DEVICE.store(opened, SeqCst);
            }
        }
        for _ in 0..20 {
            if inkboy_ble_stopping() {
                break;
            }
            // SAFETY: The connection task holds no lock during its retry delay.
            unsafe {
                inkboy_ble_delay(100);
            }
        }
    }
    TASK_RUNNING.store(false, SeqCst);
}
#[unsafe(no_mangle)]
pub extern "C" fn ble_gamepad_start() -> i32 {
    if !STACK_READY.load(SeqCst) {
        // SAFETY: The controller owner initializes the stack before publishing readiness to the connector.
        let error = unsafe { inkboy_ble_init_stack() };
        if error != 0 {
            return error;
        }
        STACK_READY.store(true, SeqCst);
    }
    STOPPING.store(false, SeqCst);
    if TASK_RUNNING.swap(true, SeqCst) {
        return 0;
    }
    // SAFETY: The running flag reserves one connector task and stack setup completed above.
    if unsafe { inkboy_ble_spawn() } {
        return 0;
    }
    TASK_RUNNING.store(false, SeqCst);
    0x101
}
fn wait_for(done: impl Fn() -> bool, timeout: u32) -> bool {
    let mut elapsed = 0;
    while !done() {
        if elapsed >= timeout {
            return false;
        }
        // SAFETY: The controller task may block between polls without holding a callback lock.
        unsafe {
            inkboy_ble_delay(20);
        }
        elapsed += 20;
    }
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn ble_gamepad_stop() -> i32 {
    STOPPING.store(true, SeqCst);
    if !wait_for(|| !TASK_RUNNING.load(SeqCst), 10_000) {
        return TIMEOUT;
    }
    let opened = DEVICE.load(SeqCst);
    if !opened.is_null() {
        // SAFETY: The connector has stopped and the SDK receives the current non-null device handle.
        if unsafe { inkboy_ble_close(opened) } != 0 {
            DEVICE.store(ptr::null_mut(), SeqCst);
        } else if !wait_for(|| DEVICE.load(SeqCst).is_null(), 2_000) {
            return TIMEOUT;
        }
    }
    RAW.store(0, SeqCst);
    CONNECTED.store(false, SeqCst);
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn ble_gamepad_connected() -> bool {
    CONNECTED.load(SeqCst)
        && REPORTS.load(SeqCst) > 0
        && now_ms().wrapping_sub(LAST_REPORT.load(SeqCst)) < 2000
}
#[unsafe(no_mangle)]
pub extern "C" fn ble_gamepad_raw() -> u8 {
    if ble_gamepad_connected() {
        RAW.load(SeqCst) as u8
    } else {
        0
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn ble_gamepad_reports() -> u32 {
    REPORTS.load(SeqCst)
}
mod sdk;
