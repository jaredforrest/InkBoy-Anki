use super::*;
extern "C" fn disconnected() -> bool {
    false
}
extern "C" fn connected() -> bool {
    true
}
extern "C" fn idle_now() -> bool {
    // SAFETY: This callback sets the back flag inline before returning to the menu.
    unsafe {
        IDLE_BACK = true;
    }
    true
}
fn choose_once(title: &CStr, status: u32, waits: u32) -> i32 {
    // SAFETY: Reset private counters before entering the synchronous chooser.
    unsafe {
        INPUT_STEP = 0;
        IDLE_BACK = false;
        STATUS = status;
        BACK_AFTER = waits;
        fake_input_waits = 0;
        fake_menu_idle_calls = 0;
        SERVICES = 0;
        MENU_DRAWS = 0;
    }
    choose(title, c"", ITEMS, &mut 0, None)
}
fn check_connected_waits() {
    // SAFETY: The case drives the simulated USB clock and idle callbacks on one thread.
    unsafe {
        /* USB: PC stays awake 10 s after input as before, then waits the same way. */
        assert!(
            choose_once(c"SETTINGS", USB_PC, 1) == -1
                && fake_input_waits == 1
                && fake_menu_idle_calls == 0
        );
        assert!(fake_input_last_deadline == fake_input_last_wait_at + 750000);
        assert!(
            choose_once(c"SETTINGS", USB_PC, 3) == -1
                && fake_input_waits == 2
                && fake_menu_idle_calls == 1
        );
        assert!(
            fake_input_last_deadline - fake_input_last_wait_at > 10_000_000 - 1100000
                && fake_menu_idle_last_deadline == i64::MAX
        );
        fake_input_connected = Some(connected); /* Wired reports connected through input_connected() as well. */
        /* Wired is connected but not remote: no 10 ms polling, only the panel's own deadline. */
        assert!(
            choose_once(c"SETTINGS", WIRED_CONNECTED, 1) == -1
                && fake_menu_idle_last_deadline - fake_menu_idle_last_at > 10000
        );
        assert!(
            choose_once(c"SETTINGS", BLE_CONNECTED, 1) == -1
                && fake_menu_idle_last_deadline == fake_menu_idle_last_at + 10000
        );
        let began = host_clock_us;
        assert!(choose_once(c"SETTINGS", BLE_CONNECTED, 1500) == -1);
        assert!(host_clock_us - began >= 14900000); /* No zero-length waits with a controller. */
        assert!(screen_close());
    }
}

pub(super) fn run() {
    // SAFETY: The test owns the connection flags and wait counters throughout this script.
    unsafe {
        start(10);
        fake_input_wait_to_deadline = true;
        fake_input_connected = Some(disconnected);
        fake_menu_idle_hook = Some(idle_now);
        assert!(choose_once(c"SETTINGS", USB_OFF, 99) == -1); /* Clean first draw: sleeps at once, nothing due. */
        assert!(
            fake_menu_idle_calls == 1
                && fake_input_waits == 0
                && fake_menu_idle_last_deadline == i64::MAX
        );
        fake_menu_idle_hook = None;
        /* Partial draw: sleeps through settling's end to the analog power-down, which runs on time. */
        assert!(choose_once(c"SETTINGS", USB_OFF, 2) == -1 && OFFS == 1 && fake_input_waits == 0);
        assert!(ANALOG_OFF_AT == UPDATE_END + 750000 && fake_menu_idle_last_deadline == i64::MAX);
        assert!(
            choose_once(c"SETTINGS", BLE_WAIT, 1) == -1
                && fake_menu_idle_last_deadline == fake_menu_idle_last_at + 200000
        );
        assert!(choose_once(c"HOME", USB_WAIT, 1) == -1);
        assert!(
            fake_menu_idle_last_deadline >= fake_menu_idle_last_at
                && fake_menu_idle_last_deadline <= fake_menu_idle_last_at + 200000
        );
        PARKED = true; /* Parked: the badge cannot change by itself, so no 200 ms polling. */
        let before_offs = OFFS;
        assert!(
            choose_once(c"HOME", USB_WAIT, 2) == -1
                && OFFS == before_offs + 1
                && fake_menu_idle_last_deadline == i64::MAX
        );
        FLIP_AT = 2;
        FLIP_TO = USB_CONNECTED; /* A host stop/start rechecks the badge at once. */
        assert!(
            choose_once(c"HOME", USB_WAIT, 1) == -1
                && MENU_DRAWS == 2
                && DRAW_AT[1] - DRAW_AT[0] < 200000
        );
        PARKED = false;
        FLIP_AT = 0;
        PROBE_DEADLINE = host_clock_us + 300000; /* A running connection attempt ends before analog power-down. */
        assert!(
            choose_once(c"SETTINGS", USB_OFF, 1) == -1
                && fake_menu_idle_last_deadline == PROBE_DEADLINE
        );
        PROBE_DEADLINE = i64::MAX;
        check_connected_waits();
    }
}
