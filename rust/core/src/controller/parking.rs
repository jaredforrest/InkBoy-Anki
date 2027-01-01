use super::{
    CONSOLE, IGNORE_DP, PARKED, PLUG_WAKE, PROBE_UNTIL, RUNNING, SeqCst, Transport, active,
    controller_connected, esp_timer_get_time, sdk, start_and_log, stop_transport, usb_detect_begin,
    usb_detect_end, usb_detect_plugged, usb_detect_wakeup, usb_gamepad_running,
};

pub(super) fn attach() {
    if !PARKED.load(SeqCst) {
        return;
    }
    // SAFETY: The USB lifecycle owner disables the watch before releasing the parked detector.
    unsafe {
        sdk::watch(false);
        usb_detect_end();
    }
    PARKED.store(false, SeqCst);
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_wake() {
    if PARKED.load(SeqCst) {
        attach();
        start_and_log(Transport::Usb);
    }
}
fn detecting() -> bool {
    active() == Transport::Usb && !CONSOLE.load(SeqCst)
}
fn park(after_probe: bool) -> bool {
    let mut error = stop_transport(Transport::Usb);
    if error == 0 {
        RUNNING.store(false, SeqCst);
        // SAFETY: Detection takes ownership of the data pin only after the host has stopped.
        error = unsafe { usb_detect_begin() };
        if error != 0 {
            start_and_log(Transport::Usb);
        }
    }
    if error != 0 {
        PROBE_UNTIL.with(|until| *until = i64::MAX);
    } else {
        PARKED.store(true, SeqCst);
        // SAFETY: Successful detector setup precedes sampling the data line.
        let ignore = after_probe && unsafe { usb_detect_plugged() };
        IGNORE_DP.store(ignore, SeqCst);
        if !ignore {
            sdk::watch(true);
        }
    }
    sdk::park(error, after_probe);
    error == 0
}
fn probe() {
    attach();
    // SAFETY: The owner restores detection only after host startup failed.
    if start_and_log(Transport::Usb) != 0 && unsafe { usb_detect_begin() } == 0 {
        PARKED.store(true, SeqCst);
        IGNORE_DP.store(true, SeqCst);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_menu_service() -> bool {
    if !detecting() {
        return false;
    }
    if !PARKED.load(SeqCst) {
        if !RUNNING.load(SeqCst) {
            return false;
        }
        if controller_connected() {
            PROBE_UNTIL.with(|until| *until = 0);
            return false;
        }
        let deadline = PROBE_UNTIL.with(|until| *until);
        if esp_timer_get_time() < deadline || !park(deadline != 0) {
            return false;
        }
        // SAFETY: The parked controller retains the detector while polling the plug level.
        if IGNORE_DP.load(SeqCst) || !unsafe { usb_detect_plugged() } {
            return true;
        }
    } else if IGNORE_DP.load(SeqCst) {
        // SAFETY: The detector is still owned while checking for release of an ignored plug.
        if !unsafe { usb_detect_plugged() } {
            IGNORE_DP.store(false, SeqCst);
            sdk::watch(true);
        }
        return false;
    // SAFETY: The parked detector retains the pin until the watch is rearmed.
    } else if !unsafe { usb_detect_plugged() } {
        sdk::watch(true);
        return false;
    }
    probe();
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_menu_deadline() -> i64 {
    if detecting() && RUNNING.load(SeqCst) && !controller_connected() {
        PROBE_UNTIL.with(|until| *until)
    } else {
        i64::MAX
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_parked() -> bool {
    PARKED.load(SeqCst)
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_plug_pending() -> bool {
    controller_parked()
        && detecting()
        // SAFETY: The parked check guards this synchronous detector sample.
        && (unsafe { usb_detect_plugged() } != IGNORE_DP.load(SeqCst))
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_host_running() -> bool {
    // SAFETY: The driver exposes a scalar host-running query independent of connection state.
    unsafe { usb_gamepad_running() }
}
#[unsafe(no_mangle)]
pub extern "C" fn controller_plug_wakeup(enable: bool) -> i32 {
    if !enable {
        if !PLUG_WAKE.swap(false, SeqCst) {
            return 0;
        }
        // SAFETY: The owner disarms the previously recorded wake source.
        return unsafe { usb_detect_wakeup(false) };
    }
    if !controller_parked() || IGNORE_DP.load(SeqCst) || !detecting() {
        return 0;
    }
    // SAFETY: Only the parked detector owner requests a wake source on its input.
    let error = unsafe { usb_detect_wakeup(true) };
    PLUG_WAKE.store(error == 0, SeqCst);
    error
}
