//! Persistent display, controller, audio and FPS settings menus.
use crate::{
    display_config::{DisplayConfig, Recovery, display_config_get, display_config_set},
    display_preset::active_preset,
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    fmt::{self, Write},
    ptr,
};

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
    fn controller_saved() -> u32;
    fn controller_transport() -> u32;
    fn controller_running() -> bool;
    fn controller_needs_restart(transport: u32) -> bool;
    fn controller_select(transport: u32) -> c_int;
    fn input_remap();
    fn power_restart(transport: u32) -> bool;
    fn game_audio_set_enabled(enabled: bool);
    fn game_audio_set_volume(db: f32);
    fn screen_failed() -> bool;
    fn screen_close() -> bool;
    fn menu_choose(
        title: *const c_char,
        subtitle: *const c_char,
        items: *const *const c_char,
        count: u32,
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
fn load(key: &CStr) -> Option<u8> {
    let mut value = 0;
    (unsafe { nvs_get_u8(SETTINGS.load(Relaxed), key.as_ptr(), &mut value) } == 0).then_some(value)
}
fn log(key: &CStr, value: u32) {
    #[cfg(target_arch = "xtensa")]
    unsafe {
        esp_log_write(
            3,
            c"player".as_ptr(),
            c"%s,%u\n".as_ptr(),
            key.as_ptr(),
            value,
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    unsafe {
        host_log(
            b'I' as c_char,
            c"player".as_ptr(),
            c"%s,%u".as_ptr(),
            key.as_ptr(),
            value,
        );
    }
}
fn log_graphics(config: &DisplayConfig) {
    #[cfg(target_arch = "xtensa")]
    unsafe {
        esp_log_write(
            3,
            c"player".as_ptr(),
            c"PLAYER_GRAPHICS,profile,%u,scene_refresh,%u\n".as_ptr(),
            config.graphics,
            u32::from(config.scene_refresh),
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    unsafe {
        host_log(
            b'I' as c_char,
            c"player".as_ptr(),
            c"PLAYER_GRAPHICS,profile,%u,scene_refresh,%u".as_ptr(),
            config.graphics,
            u32::from(config.scene_refresh),
        );
    }
}
fn log_dither(config: &DisplayConfig) {
    #[cfg(target_arch = "xtensa")]
    unsafe {
        esp_log_write(
            3,
            c"player".as_ptr(),
            c"PLAYER_DITHER_SETTINGS,black,%u,white,%u\n".as_ptr(),
            u32::from(config.dither_black_pulses),
            u32::from(config.dither_white_pulses),
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    unsafe {
        host_log(
            b'I' as c_char,
            c"player".as_ptr(),
            c"PLAYER_DITHER_SETTINGS,black,%u,white,%u".as_ptr(),
            u32::from(config.dither_black_pulses),
            u32::from(config.dither_white_pulses),
        );
    }
}
fn recovery_valid(t: &Recovery) -> bool {
    matches!(t.black_pulses, 1 | 2 | 4 | 6)
        && (4..=8).contains(&t.light_halves)
        && (2..=4).contains(&t.dark_halves)
        && matches!(t.groups, 2 | 4 | 8 | 16)
        && matches!(t.tile_edge, 8 | 16)
}
fn load_recovery(config: &mut DisplayConfig) {
    let mut blob = [0u8; 8];
    let mut size = 8;
    if unsafe {
        nvs_get_blob(
            SETTINGS.load(Relaxed),
            c"recovery".as_ptr(),
            blob.as_mut_ptr().cast(),
            &mut size,
        )
    } != 0
        || size != 8
        || blob[0] != 1
        || blob[1] > 1
        || blob[7] > 1
    {
        return;
    }
    let tuning = Recovery {
        black_pulses: blob[2],
        light_halves: blob[3],
        dark_halves: blob[4],
        groups: blob[5],
        tile_edge: blob[6],
        keep_paths: blob[7] != 0,
    };
    if recovery_valid(&tuning) {
        config.custom = tuning;
        config.custom_base = blob[1] as u32;
        config.custom_saved = true;
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn settings_ui_init(settings: u32) {
    SETTINGS.store(settings, Relaxed);
}
#[unsafe(no_mangle)]
pub extern "C" fn settings_ui_sound_enabled() -> bool {
    SOUND.load(Relaxed)
}
/// # Safety
/// Tuning points to an initialized object.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn settings_ui_save_recovery(t: *const Recovery, base: u32) -> c_int {
    let Some(t) = (unsafe { t.as_ref() }) else {
        return 0x102;
    };
    let blob = [
        1,
        base as u8,
        t.black_pulses,
        t.light_halves,
        t.dark_halves,
        t.groups,
        t.tile_edge,
        u8::from(t.keep_paths),
    ];
    let status = unsafe {
        nvs_set_blob(
            SETTINGS.load(Relaxed),
            c"recovery".as_ptr(),
            blob.as_ptr().cast(),
            blob.len(),
        )
    };
    if status != 0 {
        status
    } else {
        unsafe { nvs_commit(SETTINGS.load(Relaxed)) }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn settings_ui_load_display() {
    let mut config = display_config_get();
    if let Some(mode) = load(c"display_mode").filter(|&v| v < 3) {
        config.mode = mode as u32;
    }
    load_recovery(&mut config);
    if let Some(graphics) = load(c"graphics").filter(|&v| v < 4 && (v != 3 || config.custom_saved))
    {
        config.graphics = graphics as u32;
    }
    if let Some(refresh) = load(c"scene_refresh").filter(|&v| v <= 1) {
        config.scene_refresh = refresh != 0;
    }
    log_graphics(&config);
    if let Some(preset) = active_preset(0) {
        config.dither_black_pulses = preset.black_pulses;
        config.dither_white_pulses = preset.white_pulses;
    }
    unsafe {
        display_config_set(&config);
    }
    log_dither(&config);
    log(c"PLAYER_SETTINGS,mode", config.mode);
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
    unsafe {
        display_config_set(&config);
    }
    log(c"PLAYER_FPS,enabled", u32::from(config.show_fps));
    if let Some(border) = load(c"border").filter(|&v| v < 4) {
        config.border = border as u32;
    }
    unsafe {
        display_config_set(&config);
    }
    log(c"PLAYER_BORDER,border", config.border);
    #[cfg(feature = "gdem")]
    unsafe {
        gdem_darkness_load(SETTINGS.load(Relaxed));
    }
    if let Some(sound) = load(c"sound").filter(|&v| v <= 1) {
        SOUND.store(sound != 0, Relaxed);
    }
    if let Some(volume) = load(c"volume").filter(|v| (1..=10).contains(v)) {
        VOLUME.store(volume, Relaxed);
    }
    unsafe {
        game_audio_set_volume(volume_db(VOLUME.load(Relaxed)));
    }
    log(c"PLAYER_VOLUME,level", VOLUME.load(Relaxed) as u32);
}
/// # Safety
/// Key must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn settings_ui_save(key: *const c_char, next: u8, previous: u8) -> c_int {
    let error = unsafe { nvs_set_u8(SETTINGS.load(Relaxed), key, next) };
    if error != 0 {
        return error;
    }
    let error = unsafe { nvs_commit(SETTINGS.load(Relaxed)) };
    if error != 0 {
        unsafe {
            nvs_set_u8(SETTINGS.load(Relaxed), key, previous);
            nvs_commit(SETTINGS.load(Relaxed));
        }
    }
    error
}
struct Label {
    bytes: [u8; 40],
    used: usize,
}
impl Label {
    fn new() -> Self {
        Self {
            bytes: [0; 40],
            used: 0,
        }
    }
    fn ptr(&self) -> *const c_char {
        self.bytes.as_ptr().cast()
    }
}
impl Write for Label {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let length = text.len().min(39 - self.used);
        self.bytes[self.used..self.used + length].copy_from_slice(&text.as_bytes()[..length]);
        self.used += length;
        self.bytes[self.used] = 0;
        Ok(())
    }
}
fn choose(
    title: &CStr,
    items: &[*const c_char],
    selected: &mut u32,
    direction: *mut c_int,
) -> c_int {
    unsafe {
        menu_choose(
            title.as_ptr(),
            c"".as_ptr(),
            items.as_ptr(),
            items.len() as u32,
            selected,
            direction,
        )
    }
}
fn notice(title: &CStr, line1: &CStr, line2: &CStr) {
    unsafe {
        menu_notice(title.as_ptr(), line1.as_ptr(), line2.as_ptr());
    }
}
fn save(key: &CStr, next: u8, previous: u8) -> bool {
    (unsafe { settings_ui_save(key.as_ptr(), next, previous) }) == 0
}
fn controller_settings() {
    let connections = [c"BLUETOOTH", c"USB", c"WIRED"];
    let mut selected = 0;
    while !unsafe { screen_failed() } {
        let saved = unsafe { controller_saved() };
        let mut connection = Label::new();
        let _ = write!(
            connection,
            "CONNECTION: {}",
            connections
                .get(saved as usize)
                .unwrap_or(&c"BLUETOOTH")
                .to_str()
                .unwrap_or("")
        );
        let items = [connection.ptr(), c"MAP BUTTONS".as_ptr()];
        let choice = choose(c"CONTROLLER", &items, &mut selected, ptr::null_mut());
        if choice < 0 {
            return;
        }
        if choice == 1 {
            unsafe {
                input_remap();
            }
            continue;
        }
        let mut transport = unsafe { controller_saved() };
        let items = connections.map(CStr::as_ptr);
        let choice = choose(c"CONNECTION", &items, &mut transport, ptr::null_mut());
        if choice < 0
            || (choice as u32 == unsafe { controller_saved() }
                && choice as u32 == unsafe { controller_transport() }
                && unsafe { controller_running() })
        {
            continue;
        }
        if choice == 1
            && !unsafe {
                menu_confirm(
                    c"USB CONTROLLER".as_ptr(),
                    c"HOLD BOTH BUTTONS FOR SERIAL".as_ptr(),
                    c"USE USB".as_ptr(),
                )
            }
        {
            continue;
        }
        if unsafe { controller_needs_restart(choice as u32) } {
            unsafe {
                power_restart(choice as u32);
            }
            continue;
        }
        if !unsafe { screen_close() } {
            return;
        }
        if unsafe { controller_select(choice as u32) } != 0 {
            notice(
                c"CONTROLLER ERROR",
                c"COULD NOT SWITCH CONTROLLER",
                if unsafe { controller_running() } {
                    c"PREVIOUS CONTROLLER KEPT"
                } else {
                    c"CHOOSE ONE AGAIN"
                },
            );
        }
    }
}
fn sound_settings() {
    let mut selected = 0;
    while !unsafe { screen_failed() } {
        let sound = SOUND.load(Relaxed);
        let volume = VOLUME.load(Relaxed);
        let mut label = Label::new();
        let _ = write!(label, "GAME SOUND: {}", if sound { "ON" } else { "OFF" });
        let mut level = Label::new();
        let _ = write!(level, "VOLUME: {volume}");
        let items = [label.ptr(), level.ptr()];
        let mut direction = 1;
        let choice = choose(c"SOUND", &items, &mut selected, &mut direction);
        if choice < 0 {
            return;
        }
        if choice == 0 {
            if !save(c"sound", u8::from(!sound), u8::from(sound)) {
                notice(
                    c"SETTINGS ERROR",
                    c"COULD NOT SAVE SETTING",
                    c"PREVIOUS VALUE KEPT",
                );
            } else {
                unsafe {
                    SOUND.store(!sound, Relaxed);
                    game_audio_set_enabled(SOUND.load(Relaxed));
                }
            }
            continue;
        }
        let next = if direction < 0 {
            volume.saturating_sub(1).max(1)
        } else {
            volume.saturating_add(1).min(10)
        };
        if next == volume {
            continue;
        }
        if !save(c"volume", next, volume) {
            notice(
                c"SETTINGS ERROR",
                c"COULD NOT SAVE VOLUME",
                c"PREVIOUS VALUE KEPT",
            );
        } else {
            unsafe {
                VOLUME.store(next, Relaxed);
                game_audio_set_volume(volume_db(next));
            }
            log(c"PLAYER_VOLUME,level", next as u32);
        }
    }
}
fn fps_settings() {
    let mut selected = 0;
    while !unsafe { screen_failed() } {
        let mut config = display_config_get();
        let mut label = Label::new();
        let _ = write!(
            label,
            "SHOW FPS: {}",
            if config.show_fps { "ON" } else { "OFF" }
        );
        if choose(c"FPS", &[label.ptr()], &mut selected, ptr::null_mut()) < 0 {
            return;
        }
        if !save(
            c"show_fps",
            u8::from(!config.show_fps),
            u8::from(config.show_fps),
        ) {
            notice(
                c"SETTINGS ERROR",
                c"COULD NOT SAVE SETTING",
                c"PREVIOUS VALUE KEPT",
            );
        } else {
            config.show_fps = !config.show_fps;
            unsafe {
                display_config_set(&config);
            }
        }
    }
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
    while !unsafe { screen_failed() } {
        match choose(c"SETTINGS", items, &mut selected, ptr::null_mut()) {
            c if c < 0 => return,
            0 => unsafe { video_ui_open() },
            1 => controller_settings(),
            2 => sound_settings(),
            3 if !cfg!(feature = "gdem") => fps_settings(),
            _ => unsafe { usb_sd_request() },
        }
    }
}
