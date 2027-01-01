#[path = "support/empty_display.rs"]
mod empty_display;
use crate::{
    fake_game_storage::{fake_storage, fake_storage_reset},
    fake_menu::fake_menu_notices,
};
use inkboy_core::{
    display_config::*, display_preset::*, game_video::*, settings_ui::*, video_ui::*,
};
use std::{
    ffi::{CStr, c_char, c_void},
    fs,
    path::Path,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};
#[path = "support/video_files.rs"]
mod files;
#[path = "support/menu_script.rs"]
mod menu;
#[path = "support/video_tuning.rs"]
mod tuning;

#[unsafe(no_mangle)]
pub extern "C" fn gray_settings_ui_open() {}
#[unsafe(no_mangle)]
pub extern "C" fn gray_settings_ui_transition_test() {}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_settings_ui_activate(p: *const Preset, modified: bool) -> i32 {
    // SAFETY: The caller's borrowed preset remains valid through the active-settings copy.
    unsafe { display_preset_set_active(p, modified) }
}
static SECOND: AtomicBool = AtomicBool::new(false);
#[unsafe(no_mangle)]
pub extern "C" fn game_session_name() -> *const c_char {
    if SECOND.load(Relaxed) {
        c"mario.gb".as_ptr()
    } else {
        c"zelda.gb".as_ptr()
    }
}
fn entry() -> *const c_void {
    game_session_name().cast()
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_session_set_video(video: *const GameVideo) -> i32 {
    // SAFETY: The selected game entry and borrowed video record are live through the save.
    let code = unsafe { game_video_save(entry(), video) };
    if code == 0 {
        // SAFETY: The configuration copies this video record before the function returns.
        unsafe {
            display_config_set_game_video(video);
        }
    }
    code
}
unsafe extern "C" {
    fn host_fakes_reset();
    fn nvs_open(space: *const c_char, mode: i32, h: *mut u32) -> i32;
    fn host_nvs_seed(
        space: *const c_char,
        key: *const c_char,
        kind: u32,
        data: *const u8,
        len: usize,
    );
    static mut host_nvs_set_error: i32;
}

fn play(steps: &'static str, open: extern "C" fn()) {
    for line in steps.lines() {
        let mut fields = line.split('\t');
        let choice = fields.next().unwrap().parse().unwrap();
        let title = fields.next().unwrap();
        let expected = fields.next().unwrap();
        assert!(fields.next().is_none());
        menu::expect(title, choice, 1, move |_, labels, _| {
            assert!(
                labels.iter().all(|label| label.len() <= 30),
                "small menu labels: {labels:?}"
            );
            if expected != "*" {
                assert_eq!(labels.join(","), expected, "menu {title}");
            }
        });
    }
    menu::play(|| open());
}
fn load(second: bool) {
    SECOND.store(second, Relaxed);
    let mut v = GameVideo::default();
    // SAFETY: The selected entry is live and the local output is writable throughout load.
    unsafe {
        assert_eq!(game_video_load(entry(), &mut v), 0);
        display_config_set_game_video(&v);
    }
}
fn restart() {
    let mut cfg: DisplayConfig = empty_display::config();
    cfg.mode = 1;
    cfg.graphics = 1;
    cfg.custom_base = 1;
    // SAFETY: The initialized restart configuration is borrowed only for the synchronous copy.
    unsafe {
        display_config_set(&cfg);
    }
    settings_ui_load_display();
    settings_ui_load_toggles();
}
fn per_game() {
    load(false);
    play(
        include_str!("support/video/override_graphics.tsv"),
        video_ui_open_game,
    );
    load(true);
    assert_eq!(display_config_game_video().overrides, 0);
    assert_eq!(display_config_for_game().graphics, 1);
    play(
        include_str!("support/video/override_mode.tsv"),
        video_ui_open_game,
    );
    play(
        include_str!("support/video/change_global.tsv"),
        video_ui_open,
    );
    load(false);
    let c = display_config_for_game();
    assert_eq!(
        (c.mode, c.border, c.graphics, c.scene_refresh),
        (1, 3, 0, true)
    );
    assert_eq!(display_config_get().graphics, 2);
    display_config_set_playing(true);
    assert_eq!(display_config_get().graphics, 0);
    display_config_set_playing(false);
    assert_eq!(display_config_get().graphics, 2);
    play(
        include_str!("support/video/clear_override.tsv"),
        video_ui_open_game,
    );
    assert!(!Path::new("zelda.gb.video").exists() && Path::new("mario.gb.video").exists());
    load(true);
    assert_eq!(display_config_for_game().mode, 0);
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    assert_eq!(argc, 2);
    std::env::set_current_dir(std::env::var_os("HOST_TEST_DIR").unwrap()).unwrap();
    // SAFETY: Reset process-local host storage before configuring either game's overrides.
    unsafe {
        host_fakes_reset();
    }
    fake_storage_reset();
    let mut h = 0;
    // SAFETY: The private card root has room for the dot and its trailing zero.
    unsafe {
        fake_storage.root[0] = 46;
        fake_storage.root[1] = 0;
        assert_eq!(nvs_open(c"gamepad".as_ptr(), 1, &mut h), 0);
    }
    settings_ui_init(h);
    assert_eq!(display_preset_load_active(), 0);
    assert_eq!(display_config_get().graphics, 1);
    assert!(!display_config_get().scene_refresh);
    restart();
    // SAFETY: The checked argument index supplies a terminated video case selector.
    match unsafe { CStr::from_ptr(*argv.add(1)) }.to_bytes() {
        b"profiles" => tuning::profiles(),
        b"global" => tuning::global(),
        b"custom" => tuning::custom(),
        b"overrides" => per_game(),
        b"files" => files::run(),
        _ => panic!(),
    }
    0
}
