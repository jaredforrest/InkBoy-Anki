//! Wi-Fi session state and retry policy. SDK configuration and event groups
//! stay in the platform bridge.
use core::{
    ffi::{CStr, c_char},
    sync::atomic::{AtomicBool, Ordering::SeqCst},
};
static ACTIVE: AtomicBool = AtomicBool::new(false);
unsafe extern "C" {
    fn inkboy_wifi_prepare(ssid: *const c_char, password: *const c_char) -> i32;
    fn inkboy_wifi_cleanup();
    fn inkboy_wifi_wait() -> bool;
    fn inkboy_wifi_set_connected(value: bool);
    fn inkboy_wifi_log_start(error: i32);
    fn inkboy_wifi_log_timeout();
    fn esp_wifi_connect() -> i32;
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_wifi_disconnected() {
    if ACTIVE.load(SeqCst) {
        // SAFETY: The registered disconnect handler requests reconnection only during the active session.
        unsafe {
            inkboy_wifi_set_connected(false);
            esp_wifi_connect();
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_wifi_connected() {
    // SAFETY: The SDK invokes the registered IP handler with the session event group installed.
    unsafe {
        inkboy_wifi_set_connected(true);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn anki_wifi_stop() {
    ACTIVE.store(false, SeqCst);
    // SAFETY: The owner disables reconnection before retiring this session’s event handlers and driver.
    unsafe {
        inkboy_wifi_cleanup();
    }
}
/// # Safety
/// Non-null arguments must remain readable NUL-terminated strings through this call.
/// The reviewer task must serialize session startup and teardown.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_wifi_start(ssid: *const c_char, password: *const c_char) -> bool {
    if ssid.is_null() || password.is_null() {
        return false;
    }
    // SAFETY: The caller retains both terminated strings during credential validation.
    let (network, secret) = unsafe { (CStr::from_ptr(ssid), CStr::from_ptr(password)) };
    if network.is_empty() || network.to_bytes().len() > 32 || secret.to_bytes().len() > 64 {
        return false;
    }
    // SAFETY: Both strings are live and their byte lengths fit the station configuration fields.
    let error = unsafe { inkboy_wifi_prepare(ssid, password) };
    if error != 0 {
        // SAFETY: The log receives only the SDK error number, with no borrowed credential storage.
        unsafe {
            inkboy_wifi_log_start(error);
        }
        anki_wifi_stop();
        return false;
    }
    ACTIVE.store(true, SeqCst);
    // SAFETY: Preparation installed the driver and event group. The same task owns them until stop.
    if unsafe { esp_wifi_connect() } != 0 || !unsafe { inkboy_wifi_wait() } {
        // SAFETY: The timeout bridge takes no arguments and runs before driver teardown.
        unsafe {
            inkboy_wifi_log_timeout();
        }
        anki_wifi_stop();
        return false;
    }
    true
}
