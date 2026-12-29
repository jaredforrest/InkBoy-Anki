// Test firmware only. Commands expire on the same wrapping millisecond clock.
use super::sdk;
use core::{
    ffi::{c_char, c_void},
    ptr::null_mut,
    sync::atomic::{AtomicU32, Ordering::SeqCst},
};
static BUTTON: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static EXPIRY: AtomicU32 = AtomicU32::new(0);
static MASK: AtomicU32 = AtomicU32::new(0);

#[repr(C)]
struct Buffers {
    tx: u32,
    rx: u32,
}
unsafe extern "C" {
    fn esp_timer_get_time() -> i64;
    fn esp_log_write(level: i32, tag: *const c_char, fmt: *const c_char, ...);
    fn usb_serial_jtag_driver_install(config: *const Buffers) -> i32;
    fn usb_serial_jtag_read_bytes(buf: *mut u8, length: u32, ticks: u32) -> i32;
    fn usb_serial_jtag_is_connected() -> bool;
    fn controller_transport() -> u32;
    fn controller_running() -> bool;
    fn controller_connected() -> bool;
    fn usb_gamepad_running() -> bool;
    fn nvs_open(name: *const c_char, mode: i32, handle: *mut u32) -> i32;
    fn nvs_get_u8(handle: u32, key: *const c_char, out: *mut u8) -> i32;
    fn nvs_close(handle: u32);
    fn vTaskDelay(ticks: u32);
    fn xTaskCreatePinnedToCore(
        task: extern "C" fn(*mut c_void),
        name: *const c_char,
        stack: u32,
        arg: *mut c_void,
        priority: u32,
        handle: *mut *mut c_void,
        core: i32,
    ) -> i32;
}
fn now() -> u32 {
    (unsafe { esp_timer_get_time() } / 1000) as u32
}
fn live(end: &AtomicU32) -> bool {
    end.load(SeqCst).wrapping_sub(now()) as i32 > 0
}
#[unsafe(no_mangle)]
extern "C" fn diagnostics_gpio(pin: i32) -> i32 {
    if live(&BUTTON[usize::from(pin == sdk::WS154_BTN_PWR as i32)]) {
        0
    } else {
        -1
    }
}
#[unsafe(no_mangle)]
extern "C" fn diagnostics_controller() -> i32 {
    if live(&EXPIRY) {
        MASK.load(SeqCst) as i32
    } else {
        -1
    }
}
fn usb_state() {
    let mut handle = 0;
    let mut saved = 0;
    unsafe {
        if nvs_open(c"gamepad".as_ptr(), 0, &mut handle) == 0 {
            nvs_get_u8(handle, c"controller".as_ptr(), &mut saved);
            nvs_close(handle);
        }
        esp_log_write(
            3,
            c"test".as_ptr(),
            c"TEST_USB,saved,%u,selected,%u,service,%u,host,%u,pc,%u,gamepad,%u\n".as_ptr(),
            u32::from(saved),
            controller_transport(),
            u32::from(controller_running()),
            u32::from(usb_gamepad_running()),
            u32::from(usb_serial_jtag_is_connected()),
            u32::from(controller_connected()),
        );
    }
}
fn command(line: &[u8]) {
    let Ok(text) = core::str::from_utf8(line) else {
        return;
    };
    unsafe {
        esp_log_write(
            3,
            c"test".as_ptr(),
            c"TEST_COMMAND,%.*s\n".as_ptr(),
            line.len() as i32,
            line.as_ptr(),
        );
    }
    let mut args = text.split_ascii_whitespace();
    if args.next() != Some("ib") {
        return;
    }
    match (args.next(), args.next()) {
        (Some(kind @ ("boot" | "pwr")), Some(n)) => {
            if let Ok(ms @ 1..=5000) = n.parse::<u32>() {
                BUTTON[usize::from(kind == "pwr")].store(now().wrapping_add(ms), SeqCst);
            }
        }
        (Some("controller"), Some(n)) => {
            if let Ok(mask) = u8::from_str_radix(n.trim_start_matches("0x"), 16) {
                MASK.store(u32::from(mask), SeqCst);
                EXPIRY.store(now().wrapping_add(5000), SeqCst);
            }
        }
        (Some("usbstate"), None) => usb_state(),
        _ => {}
    }
}
extern "C" fn console(_arg: *mut c_void) {
    let mut line = [0; 95];
    let mut len = 0;
    let error = unsafe { usb_serial_jtag_driver_install(&Buffers { tx: 256, rx: 256 }) };
    unsafe {
        esp_log_write(
            3,
            c"test".as_ptr(),
            c"TEST_CONSOLE,ready,%d\n".as_ptr(),
            error,
        );
    }
    let ticks = (sdk::CONFIG_FREERTOS_HZ / 100) as u32;
    loop {
        let mut ch = 0;
        if unsafe { usb_serial_jtag_read_bytes(&mut ch, 1, ticks) } <= 0 {
            unsafe {
                vTaskDelay(ticks);
            }
        } else if matches!(ch, b'\n' | b'\r') {
            if len > 0 {
                command(&line[..len]);
            }
            len = 0;
        } else if len < line.len() {
            line[len] = ch;
            len += 1;
        } else {
            len = 0;
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn diagnostics_start() {
    unsafe {
        xTaskCreatePinnedToCore(
            console,
            c"test_console".as_ptr(),
            4096,
            null_mut(),
            2,
            null_mut(),
            i32::MAX,
        );
    }
}
