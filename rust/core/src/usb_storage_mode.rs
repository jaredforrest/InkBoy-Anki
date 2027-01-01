//! Exclusive USB card ownership and safe exit/restart policy.
use core::{
    ffi::c_char,
    sync::atomic::{AtomicBool, Ordering::SeqCst},
};
static HOST_ACTIVE: AtomicBool = AtomicBool::new(false);
unsafe extern "C" {
    fn menu_confirm(title: *const c_char, first: *const c_char, second: *const c_char) -> bool;
    fn game_session_ensure_saved() -> bool;
    fn game_storage_close() -> i32;
    fn menu_notice(title: *const c_char, first: *const c_char, second: *const c_char);
    fn screen_message(
        title: *const c_char,
        first: *const c_char,
        second: *const c_char,
        footer: *const c_char,
    ) -> bool;
    fn game_audio_shutdown();
    fn inkboy_usb_sd_restart_for_mode();
    fn inkboy_usb_sd_restart_normal();
    fn inkboy_usb_sd_initialize() -> i32;
    fn inkboy_usb_sd_log_error(error: i32);
    fn inkboy_usb_sd_boot_down() -> bool;
    fn inkboy_usb_sd_delay();
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_usb_sd_host_active(active: bool) {
    HOST_ACTIVE.store(active, SeqCst);
}
#[unsafe(no_mangle)]
pub extern "C" fn usb_sd_request() {
    // SAFETY: The menu owns the display and supplies static strings for confirmation.
    if !unsafe {
        menu_confirm(
            c"USB SD CARD".as_ptr(),
            c"SAVE AND RESTART?".as_ptr(),
            c"ENTER USB MODE".as_ptr(),
        )
    // SAFETY: The menu task saves the current session before transferring storage ownership.
    } || !unsafe { game_session_ensure_saved() }
    {
        return;
    }
    // SAFETY: Only the session owner unmounts the card after a successful save.
    if unsafe { game_storage_close() } != 0 {
        // SAFETY: The failure notice reads static C strings while the menu is still active.
        unsafe {
            menu_notice(
                c"SD CARD ERROR".as_ptr(),
                c"COULD NOT CLOSE CARD".as_ptr(),
                c"TRY AGAIN".as_ptr(),
            );
        }
        return;
    }
    // SAFETY: The screen retains its own buffers and the supplied message strings are static.
    if !unsafe {
        screen_message(
            c"USB SD CARD".as_ptr(),
            c"CONNECT TO COMPUTER".as_ptr(),
            c"EJECT BEFORE EXIT".as_ptr(),
            c"HOLD BOOT TO EXIT".as_ptr(),
        )
    } {
        return;
    }
    // SAFETY: The owner unmounted storage before shutting down audio and requesting a mode restart.
    unsafe {
        game_audio_shutdown();
        inkboy_usb_sd_restart_for_mode();
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn usb_sd_run() {
    // SAFETY: The dedicated USB boot task owns the card and initializes the USB driver once.
    let error = unsafe { inkboy_usb_sd_initialize() };
    if error != 0 {
        // SAFETY: The error status is copied and the startup display receives only static message strings.
        unsafe {
            inkboy_usb_sd_log_error(error);
            screen_message(
                c"USB SD ERROR".as_ptr(),
                c"CHECK SD CARD".as_ptr(),
                c"HOLD BOOT TO RESTART".as_ptr(),
                c"".as_ptr(),
            );
        }
    }
    let mut held = 0u8;
    loop {
        // SAFETY: USB mode owns the configured boot input and polls it by value.
        if unsafe { inkboy_usb_sd_boot_down() } {
            held = held.saturating_add(1).min(100);
            if held >= 100 && (error != 0 || !HOST_ACTIVE.load(SeqCst)) {
                // SAFETY: The restart task retains the same button input while waiting for release.
                while unsafe { inkboy_usb_sd_boot_down() } {
                    // SAFETY: The USB task can yield during release polling without holding a display lock.
                    unsafe {
                        inkboy_usb_sd_delay();
                    }
                }
                if error != 0 || !HOST_ACTIVE.load(SeqCst) {
                    // SAFETY: The task rechecked host activity after release before requesting a normal restart.
                    unsafe {
                        inkboy_usb_sd_restart_normal();
                    }
                }
            }
        } else {
            held = 0;
        }
        // SAFETY: The dedicated USB task sleeps between polls outside critical sections.
        unsafe {
            inkboy_usb_sd_delay();
        }
    }
}
