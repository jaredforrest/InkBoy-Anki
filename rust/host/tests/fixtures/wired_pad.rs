//! MCP23017 input, wake and recovery scenarios in a synchronous host process.
use crate::{
    fake_ble_gamepad::*,
    fake_usb_gamepad::*,
    fake_wired::*,
    firmware::{
        board_power::menu_idle::{button_down, possible},
        controller::*,
        wired_pad::*,
    },
};
use std::ffi::{CStr, c_char, c_void};
#[path = "support/wired_sampling.rs"]
mod sampling;
#[path = "support/wired_setup.rs"]
mod setup;
const WIRED: u32 = 2;
const USB: u32 = 1;
const BLE: u32 = 0;
const INT: usize = 44;
const DOWN: u8 = 1;
const UP: u8 = 4;
const RIGHT: u8 = 8;
const B: u8 = 32;
const A: u8 = 64;
const START: u8 = 128;
const SPACE: *const c_char = c"gamepad".as_ptr();
const KEY: *const c_char = c"controller".as_ptr();
type Task = *mut c_void;
unsafe extern "C" {
    fn host_fakes_reset();
    fn host_nvs_seed(
        space: *const c_char,
        key: *const c_char,
        kind: i32,
        value: *const u8,
        len: usize,
    );
    fn nvs_open(space: *const c_char, mode: i32, out: *mut u32) -> i32;
    fn host_nvs_u8(space: *const c_char, key: *const c_char) -> u8;
    fn host_log_count(message: *const c_char) -> u32;
    fn host_trace_has(message: *const c_char) -> bool;
    fn host_task_find(name: *const c_char) -> Task;
    fn host_task_run(task: Task);
    fn host_task_delays() -> u32;
    fn host_gpio_interrupt_armed(pin: i32, kind: i32) -> bool;
    fn input_start_hardware_watch() -> i32;
    fn input_load_mapping(handle: u32);
    fn input_sleep_wakeup(enable: bool) -> i32;
    fn input_sample_hardware();
    fn input_board_idle() -> bool;
    fn input_buttons() -> u8;
    static mut host_gpio_wake: [bool; 48];
    static mut host_gpio_level: [i32; 48];
    static mut host_gpio_isr_calls: u32;
    static mut host_clock_us: i64;
    static mut host_delay_hook: Option<extern "C" fn()>;
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_save_idle() -> bool {
    true
}
fn watch() -> Task {
    // SAFETY: The static task name is terminated and a missing handle is rejected below.
    let task = unsafe { host_task_find(c"player_buttons".as_ptr()) };
    assert!(!task.is_null());
    task
}
fn run_watch() -> u32 {
    // SAFETY: watch checks the registered task before this inline scheduler invocation.
    unsafe {
        let start = host_task_delays();
        host_task_run(watch());
        host_task_delays() - start
    }
}
fn int_armed() -> bool {
    // SAFETY: The mock interrupt query takes the board pin and trigger as integers.
    unsafe { host_gpio_interrupt_armed(INT as i32, 4) }
}
fn boot(saved: Option<u8>, present: u32) {
    // SAFETY: Initialize the process-local bus and USB fixtures before controller setup.
    unsafe {
        host_fakes_reset();
        fake_usb_reset();
        fake_mcp_reset(present);
        fake_ble_started = false;
        fake_ble_starts = 0;
        fake_ble_stops = 0;
        if let Some(value) = saved {
            host_nvs_seed(SPACE, KEY, 1, &value, 1)
        }
        let mut handle = 0;
        assert_eq!(nvs_open(SPACE, 1, &mut handle), 0);
        assert_eq!(input_start_hardware_watch(), 0);
        controller_load(handle);
        input_load_mapping(handle);
    }
}
fn wired(present: u32) {
    boot(Some(WIRED as u8), present);
    assert!(controller_start() == 0 && controller_transport() == WIRED);
    run_watch();
}
fn levels(mask: u8) -> u16 {
    // Start is on GPB0. GPA7 and GPB7 are unused.
    !(u16::from(mask & 0x7f) | (u16::from(mask & 0x80) << 1))
}
fn decoding() {
    for mask in 0..=255 {
        let [a, b] = levels(mask).to_le_bytes();
        assert_eq!(wired_pad_decode(a, b), mask);
        assert_eq!(wired_pad_decode(a & 0x7f, b & 0x7f), mask);
    }
    assert_eq!(wired_pad_decode(0, 0), 255);
}
fn sleep() {
    wired(1);
    assert!(controller_connected() && !controller_remote_connected() && possible());
    // SAFETY: The scenario owns the wake pin and uses static terminated trace keys.
    unsafe {
        assert!(
            input_sleep_wakeup(true) == 0
                && host_gpio_wake[INT]
                && host_trace_has(c"gpio_wakeup_enable(44,4)".as_ptr())
        );
        assert!(
            input_sleep_wakeup(false) == 0
                && !host_gpio_wake[INT]
                && host_trace_has(c"gpio_wakeup_disable(44)".as_ptr())
        );
        fake_mcp_pins(levels(DOWN));
        assert!(button_down());
        run_watch();
        host_clock_us += 20_000;
        run_watch();
        assert!(controller_raw() == DOWN && !possible());
        fake_mcp_pins(levels(0));
        run_watch();
        host_clock_us += 20_000;
        run_watch();
        assert!(possible() && !button_down());
    }
}
fn other_transports() {
    boot(None, 1);
    assert_eq!(controller_start(), 0);
    // SAFETY: Only this scenario mutates the virtual interrupt pin and clock.
    unsafe {
        host_gpio_level[INT] = 0;
        assert!(!button_down() && input_sleep_wakeup(true) == 0 && !host_gpio_wake[INT]);
        assert_eq!(controller_remote_connected(), controller_connected());
        assert!(!int_armed() && fake_mcp_reads == 0);
    }
}
fn usb_stays_off() {
    wired(1);
    assert!(
        !usb_gamepad_running()
            && !controller_host_running()
            && !controller_parked()
            && !controller_plug_pending()
    );
    assert!(
        !controller_menu_service()
            && controller_menu_deadline() == i64::MAX
            && controller_toggle_usb() == 0
    );
    assert!(unsafe { fake_usb_starts == 0 } && !controller_bluetooth_started());
}
#[unsafe(no_mangle)]
pub extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    assert_eq!(argc, 2);
    // SAFETY: The checked argument slot points to the runner's terminated case selector.
    match unsafe { CStr::from_ptr(*argv.add(1)) }.to_bytes() {
        b"decoding" => decoding(),
        b"setup" => setup::probe(),
        b"missing" => setup::missing(),
        b"saved" => setup::saved(),
        b"restart" => setup::restart(),
        b"debounce" => sampling::debounce_10ms(),
        b"bounce" => sampling::short_bounce_is_ignored(),
        b"failure" => sampling::int_stuck_low_keeps_sampling(),
        b"unplug" => sampling::unplugged_pad_releases_and_sleeps(),
        b"sleep" => sleep(),
        b"others" => other_transports(),
        b"usb" => usb_stays_off(),
        _ => panic!("unknown wired-pad scenario"),
    }
    0
}
