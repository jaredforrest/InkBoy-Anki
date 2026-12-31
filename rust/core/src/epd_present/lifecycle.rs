use super::{
    CLASSIC, Handle, Presenter, Timing, c_char, esp_timer_get_time, fast_display_adopt,
    fast_display_set_dither_pulses, fast_display_set_gray_game_view, ptr, ssd1681_analog_power,
    ssd1681_create, ssd1681_destroy, ssd1681_power_on,
};

/// # Safety
/// p is an initialized, uniquely borrowed presenter with a live or null display handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_close(p: *mut Presenter) -> bool {
    unsafe { (&mut *p).close() }
}
/// # Safety
/// p is an initialized, uniquely borrowed presenter and display is a live handle transferred to it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_take(
    p: *mut Presenter,
    display: Handle,
    updates: u32,
    analog: bool,
) -> bool {
    let p = unsafe { &mut *p };
    if !p.display.is_null() || display.is_null() {
        return false;
    }
    let config = p.config();
    p.display = display;
    p.update_config(config);
    p.updates = 0;
    p.analog = analog;
    log!(
        b'I',
        p.config.log_tag,
        c"PLAYER_MENU_HANDOVER,game_updates,%u",
        updates
    );
    p.settling = p.pending();
    p.last_drive = unsafe { esp_timer_get_time() };
    p.gray_source = ptr::null();
    p.gray_view = CLASSIC;
    true
}
/// # Safety
/// p is an initialized, uniquely borrowed presenter; frame has 5000 readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_adopt(p: *mut Presenter, frame: *const u8) -> i32 {
    let p = unsafe { &mut *p };
    if !p.display.is_null() {
        return 0x103;
    }
    let config = p.config();
    let mut error = unsafe { ssd1681_create(ptr::null(), &mut p.display) };
    if error == 0 {
        error = unsafe { ssd1681_power_on(p.display) };
    }
    if error == 0 && config.mode == 0 {
        error = unsafe {
            fast_display_set_dither_pulses(config.dither_black.into(), config.dither_white.into())
        };
    }
    if error == 0 {
        error = unsafe { fast_display_adopt(p.display, frame, config.mode) };
    }
    if error != 0 {
        p.close();
        return error;
    }
    p.update_config(config);
    0
}
/// # Safety
/// p is an initialized, uniquely borrowed presenter with valid configured frame and callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present(p: *mut Presenter, changed: bool) -> bool {
    unsafe { (&mut *p).present(changed) }
}
/// # Safety
/// p is an initialized, uniquely borrowed presenter with valid configured frame and callbacks; label is a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_once(p: *mut Presenter, label: *const c_char) -> bool {
    let p = unsafe { &mut *p };
    let mut display = ptr::null_mut();
    let mut error = unsafe { ssd1681_create(ptr::null(), &mut display) };
    if error == 0 {
        error = unsafe { ssd1681_power_on(display) };
    }
    if error == 0 {
        error = p.full(display);
    }
    let off = unsafe { ssd1681_destroy(display) };
    if error == 0 {
        error = off;
    }
    log!(
        b'I',
        p.config.log_tag,
        c"PLAYER_SCREEN,%s,result,%d",
        label,
        error
    );
    if error != 0 {
        p.fail();
    }
    error == 0
}
/// # Safety
/// p is an initialized presenter accessed exclusively by its display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_service_deadline(p: *const Presenter) -> i64 {
    unsafe { (&*p).deadline() }
}
/// # Safety
/// p is an initialized, uniquely borrowed presenter with a live or null display handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_service(p: *mut Presenter) -> i32 {
    let p = unsafe { &mut *p };
    if p.settling != 0 {
        if !p.present(false) {
            return -1;
        }
    } else if p.analog && unsafe { esp_timer_get_time() } >= p.deadline() {
        let mut timing = core::mem::MaybeUninit::<Timing>::uninit();
        let error = unsafe { ssd1681_analog_power(p.display, false, timing.as_mut_ptr()) };
        p.analog = false;
        if error != 0 {
            p.close();
            p.fail();
            return -1;
        }
    }
    i32::from(p.settling != 0)
}
/// # Safety
/// p is an initialized, uniquely borrowed presenter with valid frame, callbacks and live display handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_clean(p: *mut Presenter) -> i32 {
    let p = unsafe { &mut *p };
    unsafe {
        fast_display_set_gray_game_view(p.gray_source, p.gray_view);
    }
    let config = p.config();
    let error = p.full(p.display);
    p.updates += 1;
    p.analog = false;
    p.settling = if error == 0 { p.pending() } else { 0 };
    p.update_config(config);
    error
}
