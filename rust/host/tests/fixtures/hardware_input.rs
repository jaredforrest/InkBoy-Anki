//! Hardware button timings and calibration on the deterministic host scheduler.
use std::ffi::{CStr, c_char, c_void};
#[path = "support/hardware_harness.rs"]
mod harness;
#[path = "support/hardware_interrupts.rs"]
mod interrupts;
#[path = "support/menu_panel.rs"]
mod panel;
use harness::*;
const SIMULATE_PANEL_TIME: bool = false;
const SCENARIO: u32 = 0;
const NEXT: u32 = 1;
const SELECT: u32 = 2;
const PREVIOUS: u32 = 3;
const BACK: u32 = 4;
const PC: u32 = 5;
unsafe extern "C" {
    fn host_fakes_reset();
    fn nvs_open(space: *const c_char, mode: i32, out: *mut u32) -> i32;
    fn nvs_get_blob(handle: u32, key: *const c_char, buf: *mut u8, size: *mut usize) -> i32;
    fn host_log_count(message: *const c_char) -> u32;
    fn host_trace_has(message: *const c_char) -> bool;
    fn host_task_find(name: *const c_char) -> *mut c_void;
    fn host_task_run(task: *mut c_void);
    fn host_task_delays() -> u32;
    fn host_gpio_interrupt_armed(pin: i32, kind: i32) -> bool;
    fn host_gpio_drive(pin: i32, level: i32);
    fn gpio_install_isr_service(flags: i32) -> i32;
    fn input_start_hardware_watch() -> i32;
    fn input_load_mapping(handle: u32);
    fn input_sleep_wakeup(enable: bool) -> i32;
    fn input_sample_hardware();
    fn input_clear_events();
    fn input_hardware_event() -> u32;
    fn input_set_gameplay(on: bool);
    fn input_board_idle() -> bool;
    fn input_mapping_valid() -> bool;
    fn input_calibrate() -> bool;
    static mut host_nvs_commits: u32;
    static mut host_nvs_commit_error: i32;
    static mut host_gpio_wake: [bool; 48];
    static mut host_gpio_level: [i32; 48];
    static mut host_gpio_isr_calls: u32;
    static mut host_gpio_interrupts_broken: bool;
    static mut host_clock_us: i64;
    static mut host_delay_hook: Option<extern "C" fn()>;
}
fn gestures() {
    tap(0, SELECT);
    tap(18, NEXT);
    hold(0, PREVIOUS);
    hold(18, BACK);
    // SAFETY: This scenario controls simulated pins and drives gameplay sampling synchronously.
    unsafe {
        input_set_gameplay(true);
        for (pin, event) in [(0, SELECT), (18, NEXT)] {
            sample(pin, 0, 1);
            sample(pin, 0, 30000);
            assert_eq!(input_hardware_event(), event);
            input_set_gameplay(false);
            sample(pin, 1, 10000);
            sample(pin, 1, 30000);
            assert_eq!(input_hardware_event(), 0);
            input_set_gameplay(true);
        }
        input_set_gameplay(false);
        sample(0, 0, 1);
        sample(18, 0, 1);
        sample(0, 0, 30000);
        sample(18, 0, 700000);
        release_both();
        host_gpio_level[0] = 0;
        assert_eq!(input_start_hardware_watch(), 0);
        sample(0, 1, 1000000);
        sample(0, 1, 30000);
        assert_eq!(input_hardware_event(), 0);
    }
}
fn mapping(scenario: &[u8]) {
    let mut handle = 0;
    // SAFETY: A static namespace and a writable handle slot are passed to this process's NVS fake.
    unsafe {
        assert_eq!(nvs_open(c"gamepad".as_ptr(), 1, &mut handle), 0);
        input_load_mapping(handle);
        assert!(input_mapping_valid());
        if scenario == b"cancel" {
            CANCEL_STEP = 4;
        }
        if scenario == b"failure" {
            host_nvs_commit_error = -1;
        }
        let ok = input_calibrate();
        if scenario == b"map" {
            assert!(
                ok && PROMPTS == 8
                    && panel::FULLS == 1
                    && panel::UPDATES == 7
                    && host_nvs_commits == 1
            );
            let mut old = [0; 8];
            let mut size = old.len();
            assert_eq!(
                nvs_get_blob(handle, c"buttons".as_ptr(), old.as_mut_ptr(), &mut size),
                0
            );
            assert_eq!(old, [16, 32, 128, 64, 8, 4, 1, 2]);
        } else {
            assert!(!ok && input_mapping_valid());
        }
    }
}
fn release_both() {
    sample(0, 1, 1);
    sample(18, 1, 1);
    sample(0, 1, 30000);
    assert_eq!(unsafe { input_hardware_event() }, 0);
}
fn console() {
    sample(0, 0, 1);
    sample(18, 0, 1);
    sample(0, 0, 30000);
    sample(18, 0, 2000000);
    assert!(unsafe { input_hardware_event() == PC && CONSOLE_REQUESTS == 1 });
    sample(18, 0, 2000000);
    assert!(unsafe { input_hardware_event() == 0 && CONSOLE_REQUESTS == 1 });
    release_both();
}
fn continuous() {
    sample(0, 0, 1);
    sample(18, 0, 30000);
    sample(18, 0, 1000000);
    sample(0, 1, 1);
    sample(0, 1, 30000);
    sample(18, 0, 2000000);
    assert!(unsafe { input_hardware_event() == 0 && CONSOLE_REQUESTS == 0 });
    sample(0, 0, 1);
    sample(0, 0, 1999999);
    assert_eq!(unsafe { input_hardware_event() }, 0);
    sample(0, 0, 1);
    assert!(unsafe { input_hardware_event() == PC && CONSOLE_REQUESTS == 1 });
}
#[unsafe(no_mangle)]
pub extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    assert_eq!(argc, 2);
    // SAFETY: Reset virtual GPIO and storage before installing input callbacks.
    unsafe {
        host_fakes_reset();
        input_set_gameplay(false);
        input_clear_events();
        assert_eq!(input_start_hardware_watch(), 0);
    }
    // SAFETY: The checked host argument vector contains a terminated scenario name.
    match unsafe { CStr::from_ptr(*argv.add(1)) }.to_bytes() {
        b"gestures" => gestures(),
        b"console" => console(),
        b"console_continuous" => continuous(),
        case @ (b"map" | b"cancel" | b"failure") => mapping(case),
        b"irq_broken" => interrupts::broken(),
        case => interrupts::run(case),
    }
    0
}
