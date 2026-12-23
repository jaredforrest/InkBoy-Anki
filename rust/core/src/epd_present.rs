//! Bounded e-paper presentation, handover and analog-idle power sequencing.
use crate::viewport::{CLASSIC, View};
use core::{
    ffi::{c_char, c_void},
    ptr,
};
const MAX_UPDATES: u32 = 2402 - 4;
const ANALOG_IDLE_US: i64 = 750000;
type Handle = *mut c_void;
#[repr(C)]
#[derive(Clone, Copy)]
struct Mode {
    mode: u32,
    dither_black: u8,
    dither_white: u8,
}
crate::target_abi::layout!(Mode, EPD_PRESENT_MODE_T_SIZE, EPD_PRESENT_MODE_T_ALIGN,
    mode => EPD_PRESENT_MODE_T_mode,
    dither_black => EPD_PRESENT_MODE_T_dither_black,
    dither_white => EPD_PRESENT_MODE_T_dither_white,
);
#[repr(C)]
struct Config {
    frame: *mut u8,
    mode: unsafe extern "C" fn() -> Mode,
    on_fail: unsafe extern "C" fn(),
    log_tag: *const c_char,
}
crate::target_abi::layout!(Config, EPD_PRESENT_CONFIG_T_SIZE, EPD_PRESENT_CONFIG_T_ALIGN,
    frame => EPD_PRESENT_CONFIG_T_frame,
    mode => EPD_PRESENT_CONFIG_T_mode,
    on_fail => EPD_PRESENT_CONFIG_T_on_fail,
    log_tag => EPD_PRESENT_CONFIG_T_log_tag,
);
#[repr(C)]
pub struct Presenter {
    config: Config,
    display: Handle,
    analog: bool,
    mode: u32,
    dither_black: u8,
    dither_white: u8,
    updates: u32,
    settling: u32,
    last_drive: i64,
    gray_source: *const u8,
    gray_view: View,
}
crate::target_abi::layout!(Presenter, EPD_PRESENT_T_SIZE, EPD_PRESENT_T_ALIGN,
    config => EPD_PRESENT_T_config,
    display => EPD_PRESENT_T_display,
    analog => EPD_PRESENT_T_analog,
    mode => EPD_PRESENT_T_mode,
    dither_black => EPD_PRESENT_T_dither_black,
    dither_white => EPD_PRESENT_T_dither_white,
    updates => EPD_PRESENT_T_updates,
    settling => EPD_PRESENT_T_settling,
    last_drive => EPD_PRESENT_T_last_drive,
    gray_source => EPD_PRESENT_T_gray_source,
    gray_view => EPD_PRESENT_T_gray_view,
);
#[repr(C)]
struct Timing {
    busy: i64,
    activation: i64,
    upload: i64,
    bytes: u32,
}
crate::target_abi::layout!(Timing, SSD1681_TIMING_T_SIZE, SSD1681_TIMING_T_ALIGN,
    busy => SSD1681_TIMING_T_busy_us,
    activation => SSD1681_TIMING_T_activation_us,
    upload => SSD1681_TIMING_T_upload_us,
    bytes => SSD1681_TIMING_T_upload_bytes,
);
unsafe extern "C" {
    fn fast_display_set_dither_pulses(black: u32, white: u32) -> i32;
    fn fast_display_full(display: Handle, frame: *const u8, mode: u32) -> i32;
    fn fast_display_standard_last_scans() -> u32;
    fn fast_display_gray_last_scans() -> u32;
    fn fast_display_pending(display: Handle) -> u32;
    fn fast_display_wait_slot(display: Handle, deadline: i64);
    fn fast_display_set_gray_game_view(source: *const u8, view: View);
    fn fast_display_adopt(display: Handle, frame: *const u8, mode: u32) -> i32;
    fn fast_display_update(display: Handle, frame: *const u8) -> i32;
    fn ssd1681_enable_continuous_play(display: Handle) -> i32;
    fn ssd1681_destroy(display: Handle) -> i32;
    fn ssd1681_create(config: *const c_void, display: *mut Handle) -> i32;
    fn ssd1681_power_on(display: Handle) -> i32;
    fn ssd1681_analog_power(display: Handle, on: bool, timing: *mut Timing) -> i32;
    fn esp_timer_get_time() -> i64;
    fn esp_err_to_name(error: i32) -> *const c_char;
}
macro_rules! log {
    ($level:expr,$tag:expr,$format:expr $(,$arg:expr)* )=>{{
        #[cfg(target_arch="xtensa")]
        unsafe {unsafe extern "C"{fn esp_log_write(level:i32,tag:*const c_char,format:*const c_char,...);}
            esp_log_write(if $level==b'E'{1}else{3},$tag,$format.as_ptr() $(,$arg)*);}
        #[cfg(not(target_arch="xtensa"))]
        unsafe {unsafe extern "C"{fn host_log(level:c_char,tag:*const c_char,format:*const c_char,...);}
            host_log($level as c_char,$tag,$format.as_ptr() $(,$arg)*);}
    }}
}
impl Presenter {
    fn config(&self) -> Mode {
        unsafe { (self.config.mode)() }
    }
    fn fail(&self) {
        unsafe {
            (self.config.on_fail)();
        }
    }
    fn update_config(&mut self, config: Mode) {
        self.mode = config.mode;
        self.dither_black = config.dither_black;
        self.dither_white = config.dither_white;
    }
    fn full(&self, display: Handle) -> i32 {
        let config = self.config();
        if config.mode == 0 {
            let error = unsafe {
                fast_display_set_dither_pulses(
                    config.dither_black.into(),
                    config.dither_white.into(),
                )
            };
            if error != 0 {
                return error;
            }
        }
        unsafe { fast_display_full(display, self.config.frame, config.mode) }
    }
    fn close(&mut self) -> bool {
        let error = unsafe { ssd1681_destroy(self.display) };
        self.display = ptr::null_mut();
        self.analog = false;
        self.updates = 0;
        self.settling = 0;
        if error != 0 {
            self.fail();
        }
        error == 0
    }
    fn pending(&self) -> u32 {
        unsafe { fast_display_pending(self.display) }
    }
    fn activations(&self) -> u32 {
        match self.config().mode {
            2 => unsafe { fast_display_standard_last_scans() },
            1 => unsafe { fast_display_gray_last_scans() },
            _ => 1,
        }
    }
    fn lifetime(&self) -> bool {
        self.updates >= MAX_UPDATES
    }
    fn present(&mut self, changed: bool) -> bool {
        unsafe {
            fast_display_set_gray_game_view(self.gray_source, self.gray_view);
        }
        let config = self.config();
        let started = unsafe { esp_timer_get_time() };
        let mut error = 0;
        let initial = self.display.is_null() || self.lifetime();
        if initial {
            if !self.close() {
                return false;
            }
            error = unsafe { ssd1681_create(ptr::null(), &mut self.display) };
            if error == 0 {
                error = unsafe { ssd1681_power_on(self.display) };
            }
        }
        let mode_changed = self.mode != config.mode
            || (config.mode == 0
                && (self.dither_black != config.dither_black
                    || self.dither_white != config.dither_white));
        if error == 0 && (initial || mode_changed) {
            error = self.full(self.display);
            self.updates += 1;
            self.analog = false;
            self.settling = if error == 0 { self.pending() } else { 0 };
            self.update_config(config);
        } else if error == 0 {
            error = unsafe { fast_display_update(self.display, self.config.frame) };
            self.updates += self.activations();
            if error == 0 {
                self.analog = config.mode != 2;
            }
            self.settling = self.pending();
        }
        self.last_drive = unsafe { esp_timer_get_time() };
        if changed {
            log!(
                b'I',
                self.config.log_tag,
                c"PLAYER_MENU_DRAW,initial,%u,mode,%u,total_us,%lld",
                u32::from(initial),
                self.mode,
                self.last_drive - started
            );
        }
        if error != 0 {
            let name = unsafe { esp_err_to_name(error) };
            log!(
                b'E',
                self.config.log_tag,
                c"PLAYER_MENU_ERROR,initial,%u,mode,%u,error,%s",
                u32::from(initial),
                config.mode,
                name
            );
            self.close();
            self.fail();
        }
        error == 0
    }
    fn deadline(&self) -> i64 {
        if self.settling != 0 {
            0
        } else if self.analog {
            self.last_drive + ANALOG_IDLE_US
        } else {
            i64::MAX
        }
    }
}
/// # Safety
/// p is an initialized presenter, its frame and callbacks are valid, and d is a live display handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_full_refresh(p: *mut Presenter, d: Handle) -> i32 {
    unsafe { (&*p).full(d) }
}
/// # Safety
/// p points to an initialized presenter owned by the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_partial_activations(p: *const Presenter) -> u32 {
    unsafe { (&*p).activations() }
}
/// # Safety
/// p points to an initialized presenter owned by the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_lifetime_reached(p: *const Presenter) -> bool {
    unsafe { (&*p).lifetime() }
}
/// # Safety
/// p points to an initialized, uniquely borrowed presenter with a live or null display handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_extend(p: *mut Presenter) {
    let p = unsafe { &mut *p };
    if !p.display.is_null() && unsafe { ssd1681_enable_continuous_play(p.display) } == 0 {
        p.updates = 0;
    }
}
/// # Safety
/// p points to an initialized presenter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_updates(p: *const Presenter) -> u32 {
    unsafe { (*p).updates }
}
/// # Safety
/// p points to an initialized presenter owned by the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_pending(p: *const Presenter) -> u32 {
    unsafe { (&*p).pending() }
}
/// # Safety
/// p points to an initialized presenter owned by the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_wait_slot(p: *const Presenter, deadline: i64) {
    unsafe {
        fast_display_wait_slot((*p).display, deadline);
    }
}
/// # Safety
/// p is uniquely borrowed. packed is null or valid for the classic packed frame until replaced.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_set_gray_source(p: *mut Presenter, packed: *const u8) {
    unsafe {
        epd_present_set_gray_view(p, packed, CLASSIC);
    }
}
/// # Safety
/// p is uniquely borrowed. packed is null or valid for view.width * view.height / 4 bytes until replaced, and view fits the panel.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn epd_present_set_gray_view(
    p: *mut Presenter,
    packed: *const u8,
    view: View,
) {
    unsafe {
        (*p).gray_source = packed;
        (*p).gray_view = view;
    }
}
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
