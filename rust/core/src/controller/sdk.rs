//! The application task owns the NVS handle and controls USB host lifetime.
use super::{
    AtomicU32, SeqCst, c_char, controller_transport_name, inkboy_controller_usb_disconnected,
    inkboy_controller_usb_report,
};
use crate::player_log::player_log;
use core::{ffi::c_void, ptr::null_mut};

static SETTINGS: AtomicU32 = AtomicU32::new(0);
type Event = extern "C" fn(*mut c_void);

// usb_gamepad_start copies this config. Every callback uses static state.
#[repr(C)]
struct UsbConfig {
    report: extern "C" fn(u8, *mut c_void),
    disconnected: Event,
    release: unsafe extern "C" fn(*mut c_void),
    restore: unsafe extern "C" fn(*mut c_void),
    context: *mut c_void,
}
unsafe extern "C" {
    fn usb_gamepad_start(config: *const UsbConfig) -> i32;
    fn usb_detect_watch(on: bool, isr: Option<Event>, context: *mut c_void);
    fn input_notify_from_isr();
    fn nvs_get_u8(handle: u32, key: *const c_char, value: *mut u8) -> i32;
    fn nvs_set_u8(handle: u32, key: *const c_char, value: u8) -> i32;
    fn nvs_commit(handle: u32) -> i32;
    fn esp_err_to_name(error: i32) -> *const c_char;
}
extern "C" fn plugged(_: *mut c_void) {
    // SAFETY: The plug ISR invokes the ISR-specific notifier without borrowing callback data.
    unsafe { input_notify_from_isr() }
}
extern "C" fn report(mask: u8, _: *mut c_void) {
    inkboy_controller_usb_report(mask)
}
extern "C" fn disconnected(_: *mut c_void) {
    inkboy_controller_usb_disconnected()
}
pub(super) fn watch(on: bool) {
    // SAFETY: The static callback ignores its null context and is removed when the watch is disabled.
    unsafe { usb_detect_watch(on, on.then_some(plugged), null_mut()) }
}
pub(super) fn usb_start() -> i32 {
    let config = UsbConfig {
        report,
        disconnected,
        release: console::release,
        restore: console::restore,
        context: null_mut(),
    };
    // SAFETY: The host copies the descriptor during startup. All callback functions have static lifetime.
    unsafe { usb_gamepad_start(&config) }
}
pub(super) fn load(handle: u32) -> u8 {
    SETTINGS.store(handle, SeqCst);
    let mut value = 0;
    // SAFETY: The read gets a terminated key and one writable byte for the controller choice.
    if unsafe { nvs_get_u8(handle, c"controller".as_ptr(), &mut value) } == 0 {
        value
    } else {
        0
    }
}
pub(super) fn save(value: u8) -> i32 {
    let handle = SETTINGS.load(SeqCst);
    // SAFETY: The owner retains the settings handle and the key is a static C string.
    let error = unsafe { nvs_set_u8(handle, c"controller".as_ptr(), value) };
    if error == 0 {
        // SAFETY: The same handle accepted the preceding write and is still owned by settings.
        unsafe { nvs_commit(handle) }
    } else {
        error
    }
}
pub(super) fn log(transport: u32, error: i32, warning: bool) {
    // SAFETY: Both string arguments refer to static terminated transport and SDK error names.
    unsafe {
        player_log!(
            warning,
            c"PLAYER_CONTROLLER,transport,%s,result,%s",
            controller_transport_name(transport),
            esp_err_to_name(error)
        );
    }
}
pub(super) fn access(serial: bool, error: i32) {
    // SAFETY: The serial flag is widened to unsigned and the error name is terminated.
    unsafe {
        player_log!(
            false,
            c"PLAYER_USB_ACCESS,serial,%u,result,%s",
            u32::from(serial),
            esp_err_to_name(error)
        );
    }
}
pub(super) fn park(error: i32, after_probe: bool) {
    let ignore = super::IGNORE_DP.load(super::SeqCst);
    // SAFETY: The format receives a static error name followed by two unsigned flags.
    unsafe {
        player_log!(
            false,
            c"PLAYER_USB_DETECT,park,%s,after_probe,%u,ignore,%u",
            esp_err_to_name(error),
            u32::from(after_probe),
            u32::from(ignore)
        );
    }
}

mod console;

pub(super) fn diagnostic() -> i32 {
    #[cfg(all(target_arch = "xtensa", feature = "diagnostics"))]
    {
        unsafe extern "C" {
            fn diagnostics_controller() -> i32;
        }
        // SAFETY: The diagnostic build provides a no-argument getter returning a scalar input override.
        unsafe { diagnostics_controller() }
    }
    #[cfg(not(all(target_arch = "xtensa", feature = "diagnostics")))]
    {
        -1
    }
}
