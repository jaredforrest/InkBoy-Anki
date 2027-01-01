use super::*;
const PINS: [i32; 9] = [17, 6, 9, 10, 11, 12, 13, 42, 46];
pub(super) static mut SAVE_IDLE: bool = true;
pub(super) static mut PRESS_PIN: i32 = 0;
pub(super) static mut PRESS_US: i64 = 80000;
pub(super) static mut PLUG_WAKE_EXPECTED: bool = false;
pub(super) static mut HOOKS: usize = 0;
pub(super) static mut AWAKE_WAITS: usize = 0;
static mut RELEASE_AT: i64 = 0;
static mut ACTIONS: [i32; 2] = [TIMER; 2];
#[unsafe(no_mangle)]
pub extern "C" fn game_session_save_idle() -> bool {
    // SAFETY: Only the scenario thread changes the idle-save predicate.
    unsafe { SAVE_IDLE }
}
pub(super) fn watch() -> Task {
    // SAFETY: The task lookup borrows a static C name and the result is checked below.
    let task = unsafe { host_task_find(c"player_buttons".as_ptr()) };
    assert!(!task.is_null());
    task
}
extern "C" fn let_go() {
    // SAFETY: This virtual timer callback alone advances the pending pin release.
    unsafe {
        if RELEASE_AT != 0 && host_clock_us >= RELEASE_AT {
            RELEASE_AT = 0;
            host_gpio_drive(PRESS_PIN, 1);
        }
    }
}
pub(super) fn script(a: i32, b: i32) {
    // SAFETY: Publish both action slots before the simulated wait hook can run.
    unsafe {
        ACTIONS = [a, b.max(TIMER)];
        HOOKS = 0;
        AWAKE_WAITS = 0;
    }
}
fn assert_holds(operation: &str) {
    for pin in PINS {
        let text = CString::new(format!("gpio_hold_{operation}({pin})")).unwrap();
        assert!(unsafe { host_trace_has(text.as_ptr()) });
    }
}
extern "C" fn blocked() {
    // SAFETY: The wait hook reads the host scheduler's counters on its calling thread.
    unsafe {
        let elapsed = i64::from(host_semaphore_wait_ticks) * 1000;
        if !host_pm_config.light_sleep_enable {
            AWAKE_WAITS += 1;
            host_clock_us += elapsed;
            return;
        }
        assert!(host_pm_config.max == 160 && host_pm_config.min == 40);
        assert_holds("en");
        assert!(
            host_gpio_wake[0] && host_gpio_wake[18] && !host_trace_has(c"gpio_hold_dis".as_ptr())
        );
        assert!(host_gpio_wake[20] == PLUG_WAKE_EXPECTED && !usb_gamepad_running());
        assert!(host_semaphore_wait_ticks <= 1000);
        let action = if HOOKS < 2 { ACTIONS[HOOKS] } else { TIMER };
        HOOKS += 1;
        host_clock_us += if action == DP_HIGH { 300000 } else { elapsed };
        match action {
            SILENT_PRESS => host_gpio_level[PRESS_PIN as usize] = 0,
            PRESS => {
                RELEASE_AT = host_clock_us + PRESS_US;
                host_delay_hook = Some(let_go);
                host_gpio_drive(PRESS_PIN, 0);
                host_task_run(watch());
            }
            DP_HIGH => host_gpio_drive(20, 1),
            DP_HIGH_SILENT | DP_LOW_SILENT => {
                host_gpio_level[20] = i32::from(action == DP_HIGH_SILENT)
            }
            TIMER => (),
            _ => panic!("invalid idle event"),
        }
    }
}
pub(super) fn start(transport: u32) {
    // SAFETY: Reset the fake host and install its callbacks before the first wait.
    unsafe {
        host_fakes_reset();
        fake_usb_reset();
        host_nvs_seed(
            c"gamepad".as_ptr(),
            c"controller".as_ptr(),
            1,
            &(transport as u8),
            1,
        );
        let mut handle = 0;
        assert_eq!(nvs_open(c"gamepad".as_ptr(), 1, &mut handle), 0);
        controller_load(handle);
        assert_eq!(controller_start(), 0);
        assert_eq!(input_start_hardware_watch(), 0);
        host_task_run(watch());
        host_pm_config = Pm {
            max: 160,
            min: 40,
            light_sleep_enable: false,
        };
        host_semaphore_wait_hook = Some(blocked);
        host_trace_clear();
        script(TIMER, -1);
    }
}
pub(super) fn before(a: &CStr, b: &CStr) -> bool {
    // SAFETY: The first borrowed trace key stays terminated through the lookup.
    let first = unsafe { host_trace_position(a.as_ptr()) };
    // SAFETY: The second trace search borrows a C string for this call only.
    first >= 0 && first < unsafe { host_trace_position(b.as_ptr()) }
}
pub(super) fn park() {
    assert!(usb_gamepad_running() && !controller_menu_service());
    // SAFETY: Advance the private clock before driving the parked watcher.
    unsafe {
        host_clock_us += 2_000_000;
        assert!(
            controller_menu_service()
                && controller_parked()
                && !usb_gamepad_running()
                && host_usb_pads_detached
        );
        assert!(
            before(c"usb_stop", c"usb_pads_detach") && host_gpio_interrupt_armed(20, HIGH_LEVEL)
        );
        assert!(
            controller_status() == USB_WAIT && controller_running() && !controller_plug_pending()
        );
        assert!(!controller_menu_service() && controller_menu_deadline() == i64::MAX);
        PLUG_WAKE_EXPECTED = true;
        host_trace_clear();
        host_log_clear();
    }
}
pub(super) fn restored() {
    // SAFETY: The synchronous restore completed before observing host and GPIO counters.
    unsafe {
        assert!(
            !host_pm_config.light_sleep_enable
                && host_pm_config.max == 160
                && host_pm_config.min == 40
        );
        assert!(
            !host_gpio_wake[0]
                && !host_gpio_wake[18]
                && !host_gpio_wake[20]
                && host_trace_has(c"esp_sleep_disable_wakeup_source(7)".as_ptr())
        );
        assert_holds("dis");
        assert!(host_gpio_level[17] == 1 && host_nvs_commits == 0);
    }
}
pub(super) fn untouched() {
    // SAFETY: Only this fixture clears the host trace before the next transition.
    unsafe {
        host_trace_clear();
        script(TIMER, -1);
        assert!(!menu_idle_wait(host_clock_us + 50000) && HOOKS == 0);
        assert!(
            !host_trace_has(c"esp_pm_configure".as_ptr())
                && !host_trace_has(c"gpio_hold_en".as_ptr())
                && !host_trace_has(c"gpio_wakeup_enable".as_ptr())
        );
    }
}
pub(super) extern "C" fn press_during_stop() {
    // SAFETY: This callback drives the fixture's GPIO inline during the stop operation.
    unsafe {
        host_gpio_drive(0, 0);
        host_task_run(watch());
    }
}
pub(super) extern "C" fn connect_on_delay() {
    if usb_gamepad_running() {
        fake_usb_report(0)
    }
}
