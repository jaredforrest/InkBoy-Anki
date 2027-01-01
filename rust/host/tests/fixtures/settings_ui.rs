use crate::{
    fake_ble_gamepad::*, fake_game_audio::fake_audio_volume_db,
    fake_game_storage::fake_storage_reset, fake_input::fake_input_remaps,
    fake_menu::fake_menu_notices, fake_usb_gamepad::*, fake_wired::fake_mcp_reset,
};
use inkboy_core::{controller::*, display_config::*, display_preset::*, settings_ui::*};
use std::{
    ffi::{CStr, c_char},
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};
#[path = "support/settings_display.rs"]
mod display;
#[path = "support/menu_script.rs"]
mod menu;
#[path = "support/settings_transport.rs"]
mod transport;

static RESTARTS: AtomicU32 = AtomicU32::new(0);
static RESTART_FAILS: AtomicBool = AtomicBool::new(false);
static TUNING: AtomicU32 = AtomicU32::new(0);
static TRANSITIONS: AtomicU32 = AtomicU32::new(0);
static REQUESTS: AtomicU32 = AtomicU32::new(0);
static CHECK_LABEL: AtomicBool = AtomicBool::new(false);
static CHECK_SELECTION: AtomicBool = AtomicBool::new(false);

#[unsafe(no_mangle)]
pub extern "C" fn usb_sd_request() {
    REQUESTS.fetch_add(1, Relaxed);
}
#[unsafe(no_mangle)]
pub extern "C" fn power_restart(transport: u32) -> bool {
    if RESTART_FAILS.load(Relaxed) {
        return false;
    }
    assert_eq!(controller_save(transport), 0);
    RESTARTS.fetch_add(1, Relaxed);
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_name() -> *const c_char {
    c"".as_ptr()
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_set_video(_: *const GameVideo) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn gray_settings_ui_open() {
    TUNING.fetch_add(1, Relaxed);
}
#[unsafe(no_mangle)]
pub extern "C" fn gray_settings_ui_transition_test() {
    TRANSITIONS.fetch_add(1, Relaxed);
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_settings_ui_activate(p: *const Preset, modified: bool) -> i32 {
    // SAFETY: The local preset remains valid throughout the synchronous settings copy.
    unsafe { display_preset_set_active(p, modified) }
}
unsafe extern "C" {
    fn host_fakes_reset();
    fn host_nvs_u8(space: *const c_char, key: *const c_char) -> u8;
    fn host_nvs_seed(
        space: *const c_char,
        key: *const c_char,
        kind: u32,
        data: *const u8,
        len: usize,
    );
    static mut host_nvs_commit_error: i32;
    static mut host_nvs_set_error: i32;
    fn nvs_open(space: *const c_char, mode: i32, h: *mut u32) -> i32;
    fn nvs_commit(handle: u32) -> i32;
}
fn saved(key: &CStr) -> u8 {
    // SAFETY: Both C keys remain live for this host NVS lookup.
    unsafe { host_nvs_u8(c"gamepad".as_ptr(), key.as_ptr()) }
}
fn seed(key: &CStr, value: u8) {
    // SAFETY: The static namespace and borrowed key accompany exactly one initialized byte.
    unsafe { host_nvs_seed(c"gamepad".as_ptr(), key.as_ptr(), 1, &value, 1) }
}
fn notices() -> u32 {
    // SAFETY: The scripted menu has returned before reading the process-local notice count.
    unsafe { fake_menu_notices }
}
fn start() -> u32 {
    boot(None, 1)
}
fn boot(transport: Option<u8>, chip: u32) -> u32 {
    // SAFETY: Reset isolated host services before registering the settings callbacks.
    unsafe {
        host_fakes_reset();
        fake_ble_started = false;
        fake_ble_starts = 0;
        fake_ble_stops = 0;
        fake_ble_start_error = 0;
        fake_ble_stop_error = 0;
    }
    fake_storage_reset();
    fake_usb_reset();
    fake_mcp_reset(chip);
    RESTARTS.store(0, Relaxed);
    if let Some(value) = transport {
        seed(c"controller", value);
    }
    let mut h = 0;
    assert_eq!(unsafe { nvs_open(c"gamepad".as_ptr(), 1, &mut h) }, 0);
    settings_ui_init(h);
    controller_load(h);
    assert_eq!(controller_start(), 0);
    display::reset(0, 8);
    assert_eq!(display_preset_load_active(), 0);
    settings_ui_load_toggles();
    // SAFETY: The fixture clears notice state between synchronous menu scripts.
    unsafe {
        fake_menu_notices = 0;
        fake_input_remaps = 0;
    }
    h
}
fn step(title: &'static str, choice: i32, direction: i32) {
    menu::expect(
        title,
        choice,
        direction,
        move |_, items, selected| match title {
            "SETTINGS" => assert_eq!(
                items,
                ["DISPLAY", "CONTROLLER", "SOUND", "FPS", "USB SD CARD"]
            ),
            "CONTROLLER" => {
                assert_eq!(items.len(), 2);
                assert!(items[0].starts_with("CONNECTION:"));
                assert_eq!(items[1], "MAP BUTTONS");
                if CHECK_LABEL.swap(false, Relaxed) {
                    assert_eq!(items[0], "CONNECTION: WIRED");
                }
            }
            "CONNECTION" => {
                assert_eq!(items, ["BLUETOOTH", "USB", "WIRED"]);
                if CHECK_SELECTION.swap(false, Relaxed) {
                    assert_eq!(selected, Some(2));
                }
            }
            _ => display::check(title, items),
        },
    );
}
fn push(title: &'static str, choice: i32) {
    step(title, choice, 1);
}
fn finish() {
    push("SETTINGS", -1);
    menu::play(|| settings_ui_open());
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    assert_eq!(argc, 2);
    // SAFETY: The runner supplies a terminated scenario at the validated argument index.
    match unsafe { CStr::from_ptr(*argv.add(1)) }.to_bytes() {
        b"usb-sd" => {
            start();
            push("SETTINGS", 4);
            finish();
            assert_eq!(REQUESTS.load(Relaxed), 1);
        }
        b"standard" => display::standard(),
        b"wired" => transport::wired(),
        b"wired-fallback" => transport::fallback(),
        b"transport-failures" => transport::failures(),
        b"startup" => display::startup(),
        b"commit" => display::commit(),
        b"groups" => display::groups(),
        b"transports" => transport::switch(),
        b"failures" => display::failures(),
        b"usb-failure" => transport::usb_failure(),
        _ => panic!(),
    }
    0
}
