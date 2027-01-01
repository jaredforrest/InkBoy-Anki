use super::{
    ACTIVE, BLUETOOTH, CONSOLE, INVALID_STATE, NOT_SUPPORTED, PARKED, PROBE_UNTIL, PROBE_US,
    RUNNING, SAVED, SeqCst, TIMEOUT, Transport, active, attach, ble_gamepad_start,
    ble_gamepad_stop, controller_wake, esp_timer_get_time, inkboy_controller_usb_disconnected,
    input_watch_wake, saved, sdk, usb_gamepad_running, usb_gamepad_stop, wired_pad_start,
};

fn start_transport(transport: Transport) -> i32 {
    if transport == Transport::Ble {
        BLUETOOTH.store(true, SeqCst);
        // SAFETY: The transport owner starts BLE before publishing the running state.
        return unsafe { ble_gamepad_start() };
    }
    if transport == Transport::Wired {
        // SAFETY: The application task owns wired setup and tests the result before notifying input.
        let error = unsafe { wired_pad_start() };
        if error == 0 {
            // SAFETY: Wired initialization succeeded before this input wake notification.
            unsafe {
                input_watch_wake();
            }
        }
        return error;
    }
    if CONSOLE.load(SeqCst) {
        return 0;
    }
    let error = sdk::usb_start();
    if error == 0 {
        let deadline = esp_timer_get_time() + PROBE_US;
        PROBE_UNTIL.with(|until| *until = deadline);
    }
    error
}
pub(super) fn stop_transport(transport: Transport) -> i32 {
    if transport == Transport::Ble {
        // SAFETY: The owner is stopping the selected BLE driver on the application task.
        return unsafe { ble_gamepad_stop() };
    }
    if transport == Transport::Wired {
        return NOT_SUPPORTED;
    }
    let mut error = TIMEOUT;
    for _ in 0..3 {
        if error != TIMEOUT {
            break;
        }
        // SAFETY: The application task owns USB teardown and retains the callback definitions.
        error = unsafe { usb_gamepad_stop() };
    }
    if error == 0 {
        inkboy_controller_usb_disconnected();
    }
    error
}
pub(super) fn start_and_log(transport: Transport) -> i32 {
    let error = start_transport(transport);
    RUNNING.store(error == 0, SeqCst);
    if error == 0 {
        ACTIVE.store(transport as u32, SeqCst);
    }
    sdk::log(transport as u32, error, false);
    error
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_save(transport: u32) -> i32 {
    let Ok(transport) = Transport::try_from(transport) else {
        return 0x102;
    };
    save_transport(transport)
}
fn save_transport(transport: Transport) -> i32 {
    let error = sdk::save(transport as u8);
    if error == 0 {
        SAVED.store(transport as u32, SeqCst);
    }
    error
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_load(settings: u32) {
    let stored = sdk::load(settings);
    let saved = Transport::try_from(u32::from(stored)).unwrap_or(Transport::Ble);
    CONSOLE.store(false, SeqCst);
    SAVED.store(saved as u32, SeqCst);
    ACTIVE.store(saved as u32, SeqCst);
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_transport() -> u32 {
    active() as u32
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_saved() -> u32 {
    saved() as u32
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_running() -> bool {
    RUNNING.load(SeqCst) || PARKED.load(SeqCst)
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_start() -> i32 {
    let saved = saved();
    let error = start_and_log(saved);
    if error != 0 && saved != Transport::Ble {
        start_and_log(Transport::Ble)
    } else {
        error
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_needs_restart(transport: u32) -> bool {
    match Transport::try_from(transport) {
        Ok(value) => needs_restart(value),
        Err(()) => true,
    }
}
fn needs_restart(transport: Transport) -> bool {
    (transport == Transport::Wired) != (saved() == Transport::Wired)
        || (transport == Transport::Wired && active() != transport)
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_select(transport: u32) -> i32 {
    let Ok(transport) = Transport::try_from(transport) else {
        return 0x102;
    };
    controller_wake();
    let previous = active();
    if needs_restart(transport) {
        return INVALID_STATE;
    }
    if transport == previous && RUNNING.load(SeqCst) {
        return if transport == saved() {
            0
        } else {
            save_transport(transport)
        };
    }
    let error = if RUNNING.load(SeqCst) {
        stop_transport(previous)
    } else {
        0
    };
    if error != 0 {
        sdk::log(transport as u32, error, true);
        return error;
    }
    RUNNING.store(false, SeqCst);
    let mut error = save_transport(transport);
    if error == 0 {
        CONSOLE.store(false, SeqCst);
        error = start_and_log(transport);
    }
    if error != 0 {
        save_transport(previous);
        start_and_log(previous);
    }
    error
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_request_console() {
    CONSOLE.store(true, SeqCst);
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_toggle_usb() -> i32 {
    if active() != Transport::Usb {
        return 0;
    }
    let error = if PARKED.load(SeqCst) {
        attach();
        RUNNING.store(true, SeqCst);
        CONSOLE.store(true, SeqCst);
        0
    } else if !CONSOLE.load(SeqCst) {
        let error = stop_transport(Transport::Usb);
        if error == 0 {
            CONSOLE.store(true, SeqCst);
        }
        error
    } else {
        CONSOLE.store(false, SeqCst);
        let error = start_transport(Transport::Usb);
        if error != 0 {
            // SAFETY: The console owner samples host state by value after the transition.
            CONSOLE.store(!unsafe { usb_gamepad_running() }, SeqCst);
        }
        error
    };
    sdk::access(CONSOLE.load(SeqCst), error);
    error
}
