use crate::{
    gdem_panel::{Refresh, gdem_panel_close, gdem_panel_open, gdem_panel_refresh},
    pattern,
    sdk::{
        CONFIG_FREERTOS_HZ, ESP_RST_BROWNOUT, ESP_RST_INT_WDT, ESP_RST_PANIC, ESP_RST_TASK_WDT,
        ESP_RST_WDT, GDEM_FRAME_BYTES, GPIO_MODE_OUTPUT, WS154_BATTERY_LATCH, WS154_BTN_BOOT,
        WS154_EPD_PWR,
    },
};
use core::ffi::{CStr, c_char};

#[repr(align(4))]
struct Frame([u8; pattern::BYTES]);
static mut FRAME: Frame = Frame([0; pattern::BYTES]);
const _: () = assert!(pattern::BYTES == GDEM_FRAME_BYTES);
const POWER: i32 = WS154_EPD_PWR as i32;
const LATCH: i32 = WS154_BATTERY_LATCH as i32;
const BOOT: i32 = WS154_BTN_BOOT as i32;
const SECOND: u32 = CONFIG_FREERTOS_HZ as u32;
const FAULTS: [usize; 5] = [
    ESP_RST_PANIC,
    ESP_RST_INT_WDT,
    ESP_RST_TASK_WDT,
    ESP_RST_WDT,
    ESP_RST_BROWNOUT,
];

unsafe extern "C" {
    fn ws154_power_latch_on(pin: i32) -> i32;
    fn ws154_power_wake_on_low(pin: i32) -> i32;
    fn ws154_power_hold_for_deep_sleep(pins: *const i32, count: usize) -> i32;
    fn ws154_power_wait_released(pin: i32);
    fn gpio_deep_sleep_hold_dis();
    fn gpio_hold_dis(pin: i32) -> i32;
    fn gpio_set_level(pin: i32, level: u32) -> i32;
    fn gpio_set_direction(pin: i32, mode: i32) -> i32;
    fn esp_reset_reason() -> i32;
    fn esp_deep_sleep_start() -> !;
    fn esp_log_write(level: i32, tag: *const c_char, format: *const c_char, ...);
    fn esp_err_to_name(error: i32) -> *const c_char;
    fn vTaskDelay(ticks: u32);
    fn usb_serial_jtag_driver_install(config: *const u32) -> i32;
    fn usb_serial_jtag_read_bytes(buf: *mut u8, len: u32, ticks: u32) -> i32;
    fn usb_serial_jtag_write_bytes(buf: *const u8, len: usize, ticks: u32) -> i32;
}

fn say(message: &str) {
    // SAFETY: The USB write borrows the complete message for the duration of the call.
    unsafe {
        usb_serial_jtag_write_bytes(message.as_ptr(), message.len(), SECOND);
    }
}

fn log(level: i32, format: &CStr, error: i32) {
    // SAFETY: Each caller supplies a single string conversion matching the static SDK error name.
    unsafe {
        esp_log_write(
            level,
            c"gdem0189t61".as_ptr(),
            format.as_ptr(),
            esp_err_to_name(error),
        );
    }
}

fn setup() -> bool {
    // SAFETY: The startup task owns the board pins and installs USB before accepting panel commands.
    unsafe {
        let mut err = ws154_power_latch_on(LATCH);
        gpio_deep_sleep_hold_dis();
        gpio_hold_dis(POWER);
        if err == 0 {
            err = gpio_set_level(POWER, 1);
        }
        if err == 0 {
            err = gpio_set_direction(POWER, GPIO_MODE_OUTPUT as i32);
        }
        if err != 0 {
            log(1, c"Power setup failed: %s\n", err);
            return false;
        }
        let err = usb_serial_jtag_driver_install([256, 256].as_ptr());
        if err != 0 {
            log(1, c"USB setup failed: %s\n", err);
        }
        err == 0
    }
}

fn request() -> bool {
    say("\r\nReady. Send P to perform one full refresh.\r\n");
    if !crate::trigger::authorized(
        || {
            let mut byte = 0;
            // SAFETY: The serial driver receives a one-byte destination and a one-byte limit.
            (unsafe { usb_serial_jtag_read_bytes(&mut byte, 1, SECOND) } == 1).then_some(byte)
        },
        || say("\r\nGDEM0189T61 first-light image ready; panel off. P refreshes once.\r\n"),
        // SAFETY: The SDK reset reason query takes no pointers and returns a scalar code.
        || unsafe { esp_reset_reason() as usize },
        &FAULTS,
    ) {
        log(1, c"Refusing refresh after fault reset\n", 0);
        return false;
    }
    true
}

fn sleep() {
    // SAFETY: The board task configures wakeup and sleep after the panel shutdown sequence.
    unsafe {
        vTaskDelay(SECOND);
        let mut err = ws154_power_wake_on_low(BOOT);
        let held = [POWER, LATCH];
        if err == 0 {
            err = ws154_power_hold_for_deep_sleep(held.as_ptr(), held.len());
        }
        if err != 0 {
            log(1, c"Could not prepare sleep: %s\n", err);
            say("\r\nSleep preparation failed. Remove power and inspect the log.\r\n");
            return;
        }
        ws154_power_wait_released(BOOT);
        esp_deep_sleep_start();
    }
}

#[unsafe(no_mangle)]
extern "C" fn app_main() {
    if !setup() || !request() {
        return;
    }
    // The sole IDF startup task exclusively owns the frame and SPI transport.
    // SAFETY: The sole startup task retains the exclusive frame and panel through the blocking refresh.
    unsafe {
        let frame = &mut *(&raw mut FRAME.0);
        pattern::draw(frame);
        let mut err = gdem_panel_open();
        if err == 0 {
            err = gdem_panel_refresh(
                frame,
                Refresh {
                    full: true,
                    seed: false,
                },
            );
        }
        let shutdown = gdem_panel_close(err == 0);
        if shutdown != 0 {
            log(1, c"Panel shutdown failed: %s\n", shutdown);
            say("\r\nPanel shutdown failed. Remove power and inspect the log.\r\n");
            return;
        }
        log(3, c"First light result: %s. Panel power off.\n", err);
        say(if err == 0 {
            "\r\nFirst light complete. Panel power off.\r\n"
        } else {
            "\r\nFirst light failed. Panel power off.\r\n"
        });
    }
    sleep();
}
