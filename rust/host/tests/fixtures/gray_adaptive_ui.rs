#[path = "support/gray_menu.rs"]
mod script;
use crate::fake_gray_backend::fake_gray as backend;
use inkboy_core::{
    display_preset::{display_preset_load_active, display_preset_set_active},
    gray_plan::{Adaptive, DEFAULT_CONFIG},
    gray_settings_ui::{
        gray_adaptive_route_settings, gray_adaptive_settings, gray_settings_ui_load,
    },
};
use script::*;
use std::ffi::c_char;
const MAIN: &str = "GRAYSCALE HISTORY / DRIVE";
const ROUTES: [&str; 6] = [
    "LIGHT > BLACK > LIGHT",
    "DARK > BLACK > DARK",
    "DARK > WHITE > DARK",
    "LIGHT > WHITE > LIGHT",
    "DARK > LIGHT > DARK",
    "LIGHT > DARK > LIGHT",
];
const DEFAULTS: Adaptive = Adaptive {
    history_mode: 3,
    weak_wl: 0,
    return_delta: [-1, 0, 0, 0, 0, 0],
    reverse_percent: [150, 0, 0, 0, 0, 0],
};
unsafe extern "C" {
    fn host_nvs_erase(space: *const c_char, key: *const c_char);
}
fn finish() {
    push(MAIN, 11, 10, 1);
    play(|| gray_adaptive_settings());
}
fn change(row: i32, direction: i32) {
    push(MAIN, 11, row, direction);
    finish();
}
fn edit(p: Profile) {
    // SAFETY: Seed the private backend before the menu can query adaptive settings.
    unsafe { backend.adaptive = p.adaptive }
    seed(p)
}
fn route(i: usize, delta: i32, gain: i32) {
    push(ROUTES[i], 4, 0, delta);
    push(ROUTES[i], 4, 1, gain);
    push(ROUTES[i], 4, 3, 1);
}
fn route_menu() {
    for i in 0..6 {
        push(MAIN, 11, i as i32 + 2, 1);
        route(i, 1, 1);
        finish();
        let mut p = current();
        assert_eq!(p.adaptive.return_delta[i], if i == 0 { 0 } else { 1 });
        assert_eq!(p.adaptive.reverse_percent[i], if i == 0 { 175 } else { 50 });
        p.adaptive.return_delta[i] = DEFAULTS.return_delta[i];
        p.adaptive.reverse_percent[i] = DEFAULTS.reverse_percent[i];
        edit(p);
    }
}
fn limits() {
    route(0, -1, 1);
    play(|| gray_adaptive_route_settings(0));
    for p in [current(), stored()] {
        assert_eq!(p.adaptive.return_delta[0], -2);
        assert_eq!(p.adaptive.reverse_percent[0], 175);
    }
    for (delta, gain, direction) in [(3, 200, 1), (-3, 0, -1)] {
        let mut p = current();
        p.adaptive.return_delta[0] = delta;
        p.adaptive.reverse_percent[0] = gain;
        edit(p);
        let before = commits();
        route(0, direction, direction);
        play(|| gray_adaptive_route_settings(0));
        assert_eq!(before, commits());
        assert_eq!(current().adaptive.return_delta[0], delta);
        assert_eq!(current().adaptive.reverse_percent[0], gain);
    }
}
fn reset_policy() {
    let mut p = current();
    p.tuning.dose[0][1] = 6;
    p.adaptive.history_mode = 2;
    p.adaptive.weak_wl = 1;
    p.adaptive.return_delta[3] = 2;
    edit(p);
    label(MAIN, 11, 9, 9, "RESET THESE OPTIONS");
    finish();
    assert!(current().adaptive == DEFAULTS && unsafe { backend.adaptive == DEFAULTS });
    assert_eq!(current().tuning.dose[0][1], 6);
    let disk = stored();
    assert_eq!(disk.adaptive.history_mode, DEFAULTS.history_mode);
    assert_eq!(disk.tuning.dose[0][1], 6);
}
fn failed_edits() {
    let before = current();
    let disk = stored();
    let writes = commits();
    // SAFETY: Each edit finishes before clearing the injected allocation or commit fault.
    unsafe {
        for count in 1..=2 {
            if count == 1 {
                host_nvs_commit_error = 0x111b
            } else {
                backend.adaptive_alloc_error = true
            }
            change(1, 1);
            host_nvs_commit_error = 0;
            backend.adaptive_alloc_error = false;
            assert!(current().adaptive == before.adaptive && backend.adaptive == before.adaptive);
            assert!(stored() == disk);
            assert_eq!((commits(), notices()), (writes, count));
        }
    }
    assert_eq!(logs(c"PLAYER_GRAY_TEST_BEGIN"), 0);
}
fn boot() {
    assert!(DEFAULTS.history_mode <= 3 && DEFAULTS.weak_wl <= 2);
    assert!(DEFAULTS.return_delta.iter().all(|d| (-3..=3).contains(d)));
    assert!(
        DEFAULTS
            .reverse_percent
            .iter()
            .all(|&g| g == 0 || ((50..=200).contains(&g) && g % 25 == 0))
    );
    reset();
    let mut preset = default_preset();
    let mut p = Profile::from(preset.gray);
    p.tuning = DEFAULT_CONFIG;
    p.strength = 0;
    p.immediate = 0;
    p.holds = [255; 2];
    p.adaptive = Adaptive {
        history_mode: 0,
        ..DEFAULTS
    };
    preset.gray = p.into();
    assert_eq!(display_preset_load_active(), 0);
    assert_eq!(unsafe { display_preset_set_active(&preset, false) }, 0);
    gray_settings_ui_load();
    // SAFETY: The namespace and key are static terminated literals in this fixture's NVS.
    unsafe {
        host_nvs_erase(c"inkboy".as_ptr(), c"g_values".as_ptr());
        host_nvs_commits = 0;
    }
    for i in 1..6 {
        assert_eq!(
            (DEFAULTS.return_delta[i], DEFAULTS.reverse_percent[i]),
            (0, 0)
        );
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    boot();
    change(0, -1);
    assert!(current().adaptive.history_mode == 3 && unsafe { backend.adaptive.history_mode == 3 });
    assert_eq!(stored().adaptive.history_mode, 3);
    for weak in [1, 2, 0] {
        change(1, 1);
        assert_eq!(current().adaptive.weak_wl, weak);
    }
    route_menu();
    limits();
    reset_policy();
    failed_edits();
    0
}
