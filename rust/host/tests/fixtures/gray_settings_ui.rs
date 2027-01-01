#[path = "support/gray_menu.rs"]
mod script;
use crate::fake_gray_backend::{fake_gray as backend, fake_gray_reset};
use inkboy_core::{
    display_preset::*,
    gray_settings_ui::{gray_settings_ui_load, gray_settings_ui_open},
};
use script::*;
use std::ffi::{CStr, c_char, c_void};
unsafe extern "C" {
    fn host_nvs_u8(space: *const c_char, key: *const c_char) -> u8;
    fn host_nvs_find(space: *const c_char, key: *const c_char) -> *const c_void;
}
const TUNING: &str = "GRAYSCALE TUNING";
const LIGHTEN: &str = "LIGHTEN DOSES";
const DARKEN: &str = "DARKEN DOSES";
fn tuning(row: i32) {
    push(TUNING, 9, row, 1)
}
fn leave() {
    tuning(8);
    play(|| gray_settings_ui_open())
}
fn modified() -> bool {
    display_preset_active_modified(1)
}
fn active(name: &CStr) -> Profile {
    let mut preset = default_preset();
    assert!(unsafe { display_preset_copy_active(1, &mut preset) });
    assert_eq!(unsafe { CStr::from_ptr(preset.name.as_ptr()) }, name);
    preset.gray.into()
}
fn user() -> Preset {
    let mut p = default_preset();
    for (d, b) in p.name.iter_mut().zip(c"User 3".to_bytes_with_nul()) {
        *d = *b as c_char
    }
    p
}
fn reload() {
    assert_eq!(display_preset_load_active(), 0);
    gray_settings_ui_load()
}
fn boot() {
    reset();
    let mut initial = Profile::from(default_preset().gray);
    initial.immediate = 0;
    initial.holds = [255; 2];
    seed(initial);
    reload();
}
fn load() {
    boot();
    let expected = Profile::from(default_preset().gray);
    assert!(current() == expected);
    // SAFETY: The synchronous edit has returned before reading the private backend snapshot.
    unsafe {
        assert!(backend.config == expected.tuning && backend.adaptive == expected.adaptive);
        assert!(backend.strength == 0 && backend.immediate && backend.holds == 0xe667);
        assert!(commits() == 0 && !modified());
        let mut preset = user();
        let mut p = Profile::from(preset.gray);
        p.tuning.dose[0][1] = 9;
        p.strength = 3;
        preset.gray = p.into();
        assert_eq!(display_preset_set_active(&preset, true), 0);
        reload();
        assert!(
            current().tuning.dose[0][1] == 9
                && current().strength == 3
                && backend.strength == 3
                && backend.config.dose[0][1] == 9
        );
    }
}
fn dose() {
    boot();
    let before = commits();
    tuning(0);
    label(LIGHTEN, 13, 0, 0, "BLACK > DARK: 2");
    label(LIGHTEN, 13, 0, 0, "BLACK > DARK: 3");
    label(LIGHTEN, 13, 12, 0, "BLACK > DARK: 4");
    leave();
    assert!(current().tuning.dose[0][1] == 4 && unsafe { backend.config.dose[0][1] == 4 });
    assert!(stored().tuning.dose[0][1] == 4 && commits() == before + 2);
    assert_eq!(active(c"Default").tuning.dose[0][1], 4);
    assert!(modified() && unsafe { host_nvs_u8(c"inkboy".as_ptr(), c"g_modified".as_ptr()) == 1 });
    assert_eq!(logs(c"PLAYER_GRAY_DOSES,from,0,K,0,D,4"), 1);
    let before = commits();
    tuning(0);
    for _ in 0..9 {
        push(LIGHTEN, 13, 0, 1)
    }
    push(LIGHTEN, 13, 12, 1);
    tuning(1);
    for _ in 0..4 {
        push(DARKEN, 13, 0, -1)
    }
    push(DARKEN, 13, 12, 1);
    leave();
    let config = current().tuning;
    assert!(config.dose[0][1] == 12 && config.dose[3][2] == 1);
    assert_eq!(commits(), before + 8 + 2);
}
fn restart() {
    dose();
    let expected = current().tuning;
    seed(default_preset().gray.into());
    fake_gray_reset();
    reload();
    assert!(current().tuning == expected && unsafe { backend.config == expected });
    assert!(modified())
}
fn failure() {
    boot();
    // SAFETY: The fixture thread samples notices and applications before changing the menu.
    unsafe {
        let (before, applies) = (notices(), backend.applies);
        host_nvs_commit_error = 0x111b;
        tuning(0);
        push(LIGHTEN, 13, 0, 1);
        push(LIGHTEN, 13, 12, 1);
        leave();
        host_nvs_commit_error = 0;
        assert!(
            notices() == before + 1
                && current().tuning.dose[0][1] == 2
                && backend.applies == applies
        );
        assert!(host_nvs_find(c"inkboy".as_ptr(), c"g_values".as_ptr()).is_null() && !modified());
    }
}
fn controls() {
    boot();
    assert_eq!(unsafe { display_preset_set_active(&user(), false) }, 0);
    tuning(2);
    label(TUNING, 9, 3, 3, "SCANS/FRAME: PAIR");
    label(TUNING, 9, 5, 5, "LIGHTEN: STOCK -15V");
    label(TUNING, 9, 6, 6, "PAIR HOLD MODE: ON");
    label(TUNING, 9, 8, 2, "RETARGET DOSE: 125%");
    play(|| gray_settings_ui_open());
    for p in [current(), stored(), active(c"User 3")] {
        assert!(p.tuning.retarget_gain == 3 && p.strength == 1 && p.immediate == 0);
    }
    assert!(modified() && unsafe { backend.strength == 1 && !backend.immediate });
    tuning(0);
    push(LIGHTEN, 13, 1, 1);
    push(LIGHTEN, 13, 12, 1);
    leave();
    let holds = u16::from_le_bytes(current().holds);
    assert!(
        holds & 2 == 0
            && stored().holds == current().holds
            && unsafe { backend.holds == u32::from(holds) }
    );
}
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let args: Vec<String> = std::env::args().collect();
    assert_eq!(args.len(), 2);
    match args[1].as_str() {
        "load" => load(),
        "dose" => dose(),
        "restart" => restart(),
        "failure" => failure(),
        "controls" => controls(),
        _ => unreachable!(),
    }
    0
}
