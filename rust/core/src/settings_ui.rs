//! Persistent display, controller, audio and FPS settings menus.
pub(crate) mod label;
use crate::device_status::screen_failed;
use crate::{
    display_config::{DisplayConfig, Recovery, display_config_get, display_config_set},
    display_preset::active_preset,
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    fmt::Write,
    ptr,
};
use label::Label;

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::Relaxed};
static SETTINGS: AtomicU32 = AtomicU32::new(0);
static SOUND: AtomicBool = AtomicBool::new(true);
static VOLUME: AtomicU8 = AtomicU8::new(6);
unsafe extern "C" {
    fn nvs_get_blob(handle: u32, key: *const c_char, blob: *mut c_void, size: *mut usize) -> c_int;
    fn nvs_set_blob(handle: u32, key: *const c_char, blob: *const c_void, size: usize) -> c_int;
    fn nvs_get_u8(handle: u32, key: *const c_char, value: *mut u8) -> c_int;
    fn nvs_set_u8(handle: u32, key: *const c_char, value: u8) -> c_int;
    fn nvs_commit(handle: u32) -> c_int;
    // The three status queries only load atomic transport and task state.
    fn controller_saved() -> u32;
    fn controller_transport() -> u32;
    fn controller_running() -> bool;
    fn controller_needs_restart(transport: u32) -> bool;
    fn controller_select(transport: u32) -> c_int;
    fn input_remap();
    fn power_restart(transport: u32) -> bool;
    fn game_audio_set_enabled(enabled: bool);
    fn game_audio_set_volume(db: f32);
    fn screen_close() -> bool;
    fn menu_select_rows(
        title: *const c_char,
        subtitle: *const c_char,
        rows: crate::menu_transfer::MenuRows,
        selected: *mut u32,
        direction: *mut c_int,
    ) -> c_int;
    fn menu_notice(title: *const c_char, line1: *const c_char, line2: *const c_char);
    fn menu_confirm(title: *const c_char, question: *const c_char, action: *const c_char) -> bool;
    fn video_ui_open();
    fn usb_sd_request();
    #[cfg(feature = "gdem")]
    fn gdem_darkness_load(settings: u32);
    #[cfg(target_arch = "xtensa")]
    fn esp_log_write(level: c_int, tag: *const c_char, format: *const c_char, ...);
    #[cfg(not(target_arch = "xtensa"))]
    fn host_log(level: c_char, tag: *const c_char, format: *const c_char, ...);
}
#[unsafe(no_mangle)]
pub extern "C" fn settings_ui_init(settings: u32) {
    SETTINGS.store(settings, Relaxed);
}
#[unsafe(no_mangle)]
pub extern "C" fn settings_ui_sound_enabled() -> bool {
    SOUND.load(Relaxed)
}
fn volume_db(level: u8) -> f32 {
    3. * f32::from(level) - 30.
}
#[unsafe(no_mangle)]
pub extern "C" fn settings_ui_load_toggles() {
    let mut config = display_config_get();
    if let Some(fps) = load(c"show_fps").filter(|&v| v <= 1) {
        config.show_fps = fps != 0;
    }
    // SAFETY: startup owns the initialized display snapshot. The setter copies the updated FPS flag.
    unsafe {
        display_config_set(&config);
    }
    log(c"PLAYER_FPS,enabled", u32::from(config.show_fps));
    if let Some(border) = load(c"border").filter(|&v| v < 4) {
        config.border = border as u32;
    }
    // SAFETY: the first update retained no references to the local snapshot reused for border.
    unsafe {
        display_config_set(&config);
    }
    log(c"PLAYER_BORDER,border", config.border);
    #[cfg(feature = "gdem")]
    // SAFETY: startup opened the gamepad namespace before loading panel settings.
    unsafe {
        gdem_darkness_load(SETTINGS.load(Relaxed));
    }
    if let Some(sound) = load(c"sound").filter(|&v| v <= 1) {
        SOUND.store(sound != 0, Relaxed);
    }
    if let Some(volume) = load(c"volume").filter(|v| (1..=10).contains(v)) {
        VOLUME.store(volume, Relaxed);
    }
    // SAFETY: volume_db converts the validated 1..=10 setting into a finite gain for the audio config.
    unsafe {
        game_audio_set_volume(volume_db(VOLUME.load(Relaxed)));
    }
    log(c"PLAYER_VOLUME,level", VOLUME.load(Relaxed) as u32);
}
/// # Safety
/// Key must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn settings_ui_save(key: *const c_char, next: u8, previous: u8) -> c_int {
    // SAFETY: the key is terminated and startup opened the shared settings handle for writes.
    let error = unsafe { nvs_set_u8(SETTINGS.load(Relaxed), key, next) };
    if error != 0 {
        return error;
    }
    // SAFETY: the settings task commits the same open namespace after the byte write succeeds.
    let error = unsafe { nvs_commit(SETTINGS.load(Relaxed)) };
    if error != 0 {
        // SAFETY: the key remains borrowed through rollback and the failed commit does not close the handle.
        unsafe {
            nvs_set_u8(SETTINGS.load(Relaxed), key, previous);
            nvs_commit(SETTINGS.load(Relaxed));
        }
    }
    error
}
/// # Safety
/// Keep the item strings readable until return and provide either a null
/// direction or a separate writable int. Call from the foreground menu task.
pub(crate) unsafe fn choose(
    title: &CStr,
    items: &[*const c_char],
    selected: &mut u32,
    direction: *mut c_int,
) -> c_int {
    // SAFETY: the slice supplies exactly the advertised pointer count,
    // selected is exclusive and the menu borrows all titles and rows synchronously.
    unsafe {
        menu_select_rows(
            title.as_ptr(),
            c"".as_ptr(),
            crate::menu_transfer::MenuRows::prefix(items.as_ptr(), items.len() as u32),
            selected,
            direction,
        )
    }
}
fn notice(title: &CStr, line1: &CStr, line2: &CStr) {
    // SAFETY: the modal notice reads three borrowed C strings and retains none after dismissal.
    unsafe {
        menu_notice(title.as_ptr(), line1.as_ptr(), line2.as_ptr());
    }
}
fn save(key: &CStr, next: u8, previous: u8) -> bool {
    // SAFETY: the borrowed key covers the full transaction, including any rollback.
    (unsafe { settings_ui_save(key.as_ptr(), next, previous) }) == 0
}
#[unsafe(no_mangle)]
pub extern "C" fn settings_ui_open() {
    let mut selected = 0;
    let regular = [
        c"DISPLAY".as_ptr(),
        c"CONTROLLER".as_ptr(),
        c"SOUND".as_ptr(),
        c"FPS".as_ptr(),
        c"USB SD CARD".as_ptr(),
    ];
    let gdem = [regular[0], regular[1], regular[2], regular[4]];
    let items = if cfg!(feature = "gdem") {
        &gdem[..]
    } else {
        &regular[..]
    };
    while !screen_failed() {
        // SAFETY: both board variants use static labels and request no direction output.
        match unsafe { choose(c"SETTINGS", items, &mut selected, ptr::null_mut()) } {
            c if c < 0 => return,
            // SAFETY: the settings chooser returned control of the foreground display to this task.
            0 => unsafe { video_ui_open() },
            1 => controller_settings(),
            2 => sound_settings(),
            3 if !cfg!(feature = "gdem") => fps_settings(),
            // SAFETY: the modal menu has closed. USB mode performs its own confirmation and save check.
            _ => unsafe { usb_sd_request() },
        }
    }
}

mod preferences;
use preferences::{load, log};
pub use preferences::{settings_ui_load_display, settings_ui_save_recovery};
mod controls;
use controls::{controller_settings, fps_settings, sound_settings};
