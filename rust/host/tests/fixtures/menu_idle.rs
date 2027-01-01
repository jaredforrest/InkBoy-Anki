//! Private process per scenario. Host hooks run inline on the fake clock.
use crate::{
    fake_usb_gamepad::*,
    firmware::{board_power::menu_idle::menu_idle_wait, controller::*},
};
use std::ffi::{CStr, CString, c_char, c_void};
#[path = "support/idle_harness.rs"]
mod harness;
use harness::*;
#[path = "support/idle_guards.rs"]
mod guards;
#[path = "support/idle_service.rs"]
mod service;
#[path = "support/idle_wakeup.rs"]
mod wakeup;
type Task = *mut c_void;
type Hook = Option<extern "C" fn()>;
#[repr(C)]
struct Pm {
    max: i32,
    min: i32,
    light_sleep_enable: bool,
}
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
    fn host_log_count(message: *const c_char) -> u32;
    fn host_log_clear();
    fn host_trace_clear();
    fn host_trace_position(message: *const c_char) -> i32;
    fn host_trace_has(message: *const c_char) -> bool;
    fn host_task_find(name: *const c_char) -> Task;
    fn host_task_run(task: Task);
    fn host_gpio_interrupt_armed(pin: i32, kind: i32) -> bool;
    fn host_gpio_drive(pin: i32, level: i32);
    fn input_start_hardware_watch() -> i32;
    fn input_wait_controller() -> bool;
    fn input_set_gameplay(enabled: bool);
    fn input_board_idle() -> bool;
    fn input_hardware_event() -> u32;
    static mut host_gpio_wake: [bool; 48];
    static mut host_gpio_level: [i32; 48];
    static mut host_clock_us: i64;
    static mut host_delay_hook: Hook;
    static mut host_semaphore_wait_hook: Hook;
    static mut host_pm_config: Pm;
    static mut host_pm_configure_error: i32;
    static mut host_usb_detect_error: i32;
    static mut host_usb_pads_detached: bool;
    static mut host_usj_connected: bool;
    static mut host_nvs_commits: u32;
    static mut host_semaphore_wait_ticks: u32;
}
const USB: u32 = 1;
const BLE: u32 = 0;
const USB_CONNECTED: u32 = 5;
const USB_WAIT: u32 = 4;
const USB_PC: u32 = 6;
const INPUT_SELECT: u32 = 2;
const INPUT_PREVIOUS: u32 = 3;
const INPUT_BACK: u32 = 4;
const HIGH_LEVEL: i32 = 5;
const TIMER: i32 = 0;
const PRESS: i32 = 1;
const SILENT_PRESS: i32 = 2;
const DP_HIGH: i32 = 3;
const DP_HIGH_SILENT: i32 = 4;
const DP_LOW_SILENT: i32 = 5;

#[unsafe(no_mangle)]
pub extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    for pin in [-1, 64, i32::MAX] {
        assert_eq!(crate::firmware::board_power::ws154_power_latch_on(pin), 0x102);
    }
    assert_eq!(argc, 2);
    // SAFETY: The case argument is terminated and remains valid for the host process.
    let name = unsafe { CStr::from_ptr(*argv.add(1)) }.to_str().unwrap();
    let cases: [(&str, fn()); 21] = [
        ("usb_tap", || wakeup::check_usb_press(false)),
        ("usb_hold", || wakeup::check_usb_press(true)),
        ("dp_asleep", wakeup::check_dp_asleep),
        ("dp_missed", wakeup::check_dp_missed),
        ("dp_awake", wakeup::check_dp_awake),
        ("dp_no_controller", wakeup::check_dp_no_controller),
        ("disconnect", service::check_disconnect),
        ("gameplay", service::check_gameplay),
        ("deadline", service::check_deadline),
        ("pc_mode", service::check_pc_mode),
        ("pc_connected", service::check_pc_connected),
        ("bluetooth", service::check_bluetooth),
        ("select", guards::check_select),
        ("saving", guards::check_saving),
        ("held", guards::check_held),
        ("already_light", guards::check_already_light),
        ("press_during_stop", guards::check_press_during_stop),
        ("pm_error", guards::check_pm_error),
        ("usb_stop_fails", guards::check_usb_stop_fails),
        ("detach_fails", guards::check_detach_fails),
        ("missed_interrupt", guards::check_missed_interrupt),
    ];
    let (_, run) = cases
        .into_iter()
        .find(|(key, _)| *key == name)
        .expect("unknown menu sleep scenario");
    run();
    0
}
