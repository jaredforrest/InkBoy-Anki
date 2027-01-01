use core::{
    ffi::c_char,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};
const FACTORY: u32 = 3;
pub(super) const VCOM: [u8; 5] = [0x18, 0x20, 0x2a, 0x36, 0x44];
static LEVEL: AtomicU32 = AtomicU32::new(FACTORY);
unsafe extern "C" {
    fn nvs_get_u8(handle: u32, key: *const c_char, value: *mut u8) -> i32;
    fn settings_ui_save(key: *const c_char, next: u8, previous: u8) -> i32;
    fn ssd1681_gdem0189t61_vcom(code: u8) -> bool;
    fn esp_log_write(level: i32, tag: *const c_char, format: *const c_char, ...);
}
fn apply(level: u32) {
    let code = VCOM[level as usize];
    LEVEL.store(level, Relaxed);
    // SAFETY: The bounded lookup supplies the panel code and the log retains its static format string.
    unsafe {
        ssd1681_gdem0189t61_vcom(code);
        esp_log_write(
            3,
            c"player".as_ptr(),
            c"PLAYER_DARKNESS,level,%u,vcom,%u\n".as_ptr(),
            level,
            u32::from(code),
        );
    }
}
#[unsafe(no_mangle)]
extern "C" fn gdem_darkness_load(settings: u32) {
    let mut value = 0;
    // SAFETY: The settings owner provides a live NVS handle and one writable output byte.
    let ok = unsafe { nvs_get_u8(settings, c"darkness".as_ptr(), &mut value) } == 0;
    apply(if ok && usize::from(value) < VCOM.len() {
        value.into()
    } else {
        FACTORY
    });
}
#[unsafe(no_mangle)]
extern "C" fn gdem_darkness() -> u32 {
    LEVEL.load(Relaxed)
}
#[unsafe(no_mangle)]
extern "C" fn gdem_darkness_name(level: u32) -> *const c_char {
    match level {
        0 => c"1 LIGHTEST",
        1 => c"2",
        2 => c"3",
        4 => c"5 DARKEST",
        _ => c"4 FACTORY",
    }
    .as_ptr()
}
#[unsafe(no_mangle)]
extern "C" fn gdem_darkness_save(level: u32) -> bool {
    if level as usize >= VCOM.len() {
        return false;
    }
    let old = gdem_darkness();
    if level == old {
        return true;
    }
    // SAFETY: The static key survives persistence and the checked levels fit in u8.
    if unsafe { settings_ui_save(c"darkness".as_ptr(), level as u8, old as u8) } != 0 {
        return false;
    }
    apply(level);
    true
}

const _: extern "C" fn(u32) = gdem_darkness_load;
const _: extern "C" fn() -> u32 = gdem_darkness;
const _: extern "C" fn(u32) -> *const c_char = gdem_darkness_name;
const _: extern "C" fn(u32) -> bool = gdem_darkness_save;
