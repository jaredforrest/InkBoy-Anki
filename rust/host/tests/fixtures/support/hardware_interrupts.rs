use super::*;
static mut SCRIPT: [(i64, i32, i32); 8] = [(0, 0, 0); 8];
static mut LENGTH: usize = 0;
static mut NEXT_STEP: usize = 0;
static mut STOP_AT: i64 = i64::MAX;
const LOW: i32 = 4;
const HIGH: i32 = 5;
extern "C" fn play() {
    // SAFETY: The cursor stays below the initialized script length and advances before dispatch.
    unsafe {
        while NEXT_STEP < LENGTH && host_clock_us >= SCRIPT[NEXT_STEP].0 {
            let (_, pin, level) = SCRIPT[NEXT_STEP];
            NEXT_STEP += 1;
            host_gpio_drive(pin, level);
        }
    }
}
fn later(delay: i64, pin: i32, level: i32) {
    // SAFETY: The array write checks capacity before publishing the next step to the delay hook.
    unsafe {
        SCRIPT[LENGTH] = (host_clock_us + delay, pin, level);
        LENGTH += 1;
        host_delay_hook = Some(play);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_host_stop_sampling() -> bool {
    // SAFETY: The single virtual clock owner also sets the sampling cutoff.
    unsafe { host_clock_us >= STOP_AT }
}
fn armed(pin: i32, kind: i32) -> bool {
    // SAFETY: The mock GPIO query takes only the pin and trigger integers.
    unsafe { host_gpio_interrupt_armed(pin, kind) }
}
fn run_watch() -> u32 {
    // SAFETY: The C task name is static and the returned handle is checked before running it.
    unsafe {
        let task = host_task_find(c"player_buttons".as_ptr());
        assert!(!task.is_null());
        let before = host_task_delays();
        host_task_run(task);
        host_task_delays() - before
    }
}
pub(super) fn broken() {
    // SAFETY: Inject broken interrupts before the only simulated watcher is started.
    unsafe {
        host_gpio_interrupts_broken = true;
        later(100000, 0, 0);
        later(200000, 0, 1);
        STOP_AT = host_clock_us + 400000;
        run_watch();
        assert!(
            host_log_count(c"self_test_failed".as_ptr()) == 1 && input_hardware_event() == SELECT
        );
        assert_eq!(input_sleep_wakeup(true), 0x103);
    }
}
pub(super) fn run(case: &[u8]) {
    // SAFETY: The watcher runs inline so the interrupt count is stable on return.
    unsafe {
        assert!(run_watch() == 0 && host_gpio_isr_calls == 1);
        assert!(armed(0, LOW) && armed(18, LOW) && input_board_idle());
        host_clock_us += 60_000_000;
        assert_eq!(run_watch(), 0);
    }
    match case {
        b"irq_tap" => check_irq_tap(),
        b"irq_hold" => check_irq_hold(),
        b"irq_chord" => check_irq_chord(),
        b"irq_gameplay" => check_irq_gameplay(),
        b"irq_queue" => check_irq_queue(),
        _ => panic!("unknown hardware case"),
    }
}

fn check_irq_tap() {
    // SAFETY: Only the fixture scheduler advances ISR counts between these snapshots.
    unsafe {
        let calls = host_gpio_isr_calls;
        later(100000, 0, 1);
        host_gpio_drive(0, 0);
        assert!(host_gpio_isr_calls == calls + 1 && !armed(0, LOW) && !armed(18, LOW));
        let polls = run_watch();
        assert!(
            polls >= 12
                && polls <= 15
                && input_hardware_event() == SELECT
                && input_hardware_event() == 0
        );
        assert!(armed(0, LOW) && armed(18, LOW) && input_board_idle());
        later(20000, 18, 1);
        host_gpio_drive(18, 0); /* A 20 ms bounce never debounces into an event. */
        assert!(run_watch() <= 6 && input_hardware_event() == 0 && input_board_idle());
    }
}

fn check_irq_hold() {
    // SAFETY: Drive the registered mock pin while the scenario owns its watcher and clock.
    unsafe {
        host_gpio_drive(18, 0);
        let polls = run_watch();
        assert!(
            polls >= 72
                && polls <= 75
                && input_hardware_event() == BACK
                && input_hardware_event() == 0
        );
        assert!(armed(18, HIGH) && armed(0, LOW) && !input_board_idle()); /* Waits for release. */
        host_clock_us += 5000000;
        assert!(run_watch() == 0);
        host_gpio_drive(18, 1);
        assert!(run_watch() <= 4 && input_hardware_event() == 0 && input_board_idle());
    }
}

fn check_irq_chord() {
    // SAFETY: Pin zero belongs to this scenario's host GPIO bank and callbacks run inline.
    unsafe {
        host_gpio_drive(0, 0);
        host_gpio_level[18] = 0; /* Second press while interrupts are off: polling sees it. */
        let polls = run_watch();
        assert!(
            polls >= 199
                && polls <= 202
                && input_hardware_event() == PC
                && CONSOLE_REQUESTS == 1
                && input_hardware_event() == 0
        );
        assert!(armed(0, HIGH) && armed(18, HIGH));
        later(1, 18, 1);
        host_gpio_drive(0, 1);
        run_watch();
        assert!(input_hardware_event() == 0 && input_board_idle() && armed(0, LOW));
    }
}

fn check_irq_gameplay() {
    // SAFETY: The single virtual scheduler changes sampling mode before delivering inputs.
    unsafe {
        input_set_gameplay(true);
        host_gpio_drive(0, 0);
        assert!(run_watch() <= 4 && input_hardware_event() == SELECT && armed(0, HIGH));
        host_gpio_drive(0, 1);
        run_watch();
        assert!(input_hardware_event() == 0 && !input_board_idle());
        input_set_gameplay(false);
        assert!(input_board_idle());
    }
}

fn check_irq_queue() {
    // SAFETY: Only this scenario drives the simulated button and its interrupt callback.
    unsafe {
        host_gpio_drive(0, 0);
        later(100000, 0, 1);
        run_watch();
        assert!(!input_board_idle()); /* Queued event. */
        input_clear_events();
        assert!(input_board_idle());
        assert!(input_sleep_wakeup(true) == 0 && host_gpio_wake[0] && host_gpio_wake[18]);
        assert!(
            host_trace_has(c"gpio_wakeup_enable(0,4)".as_ptr())
                && host_trace_has(c"gpio_wakeup_enable(18,4)".as_ptr())
                && host_trace_has(c"esp_sleep_enable_gpio_wakeup".as_ptr())
        );
        assert!(
            input_sleep_wakeup(false) == 0
                && !host_gpio_wake[0]
                && !host_gpio_wake[18]
                && host_trace_has(c"esp_sleep_disable_wakeup_source(7)".as_ptr())
        );
        assert!(gpio_install_isr_service(0) == 0x103); /* Service stays installed for the panel to share. */
    }
}
