use super::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
const ADV: &str = "ADVANCED DISPLAY";
const MENU: &str = "PRESET";
const PLAIN: &str = "LOAD PRESET,SAVE AS NEW,RESTORE DEFAULT,BACK";
const WITH_SAVE: &str = "LOAD PRESET,SAVE AS NEW,SAVE,RESTORE DEFAULT,BACK";
static LEAVE: AtomicBool = AtomicBool::new(false);

fn check(labels: &[&str], prefix: &str) {
    let items = labels.join(",");
    assert!(items.starts_with(prefix), "{items} expected {prefix}");
}
pub fn push(title: &'static str, choice: i32, items: &'static str, subtitle: Option<&'static str>) {
    menu::expect(title, choice, 1, move |sub, labels, _| {
        check(labels, items);
        if let Some(expected) = subtitle {
            assert_eq!(sub, expected);
        }
    });
}
pub fn plain(choice: i32, subtitle: &'static str) {
    push(
        MENU,
        choice,
        PLAIN,
        (!subtitle.is_empty()).then_some(subtitle),
    );
}
pub fn modified(choice: i32, subtitle: &'static str) {
    push(MENU, choice, WITH_SAVE, Some(subtitle));
}
pub fn advanced(choice: i32, direction: i32, label: &str) {
    if LEAVE.swap(false, Relaxed) {
        push(ADV, -1, "", None);
    }
    if menu::empty() {
        push(
            "SETTINGS",
            0,
            "DISPLAY,CONTROLLER,SOUND,FPS,USB SD CARD",
            Some(""),
        );
    }
    let dither = display_config_get().mode == D;
    push("DISPLAY", if dither { 2 } else { 3 }, "", None);
    let expected = format!("PANEL PRESET: {label}");
    let action = match choice {
        8 => -1,
        1 => 0,
        _ => 1,
    };
    menu::expect(ADV, action, 1, move |_, labels, _| {
        if !expected.ends_with(": ") {
            check(labels, &expected);
        }
    });
    if choice == 8 {
        push("DISPLAY", -1, "", None);
        push("SETTINGS", -1, "", None);
        return;
    }
    LEAVE.store(true, Relaxed);
    if dither && choice != 1 {
        menu::expect(
            "DITHERED TUNING",
            if choice == 3 { 0 } else { 1 },
            direction,
            |_, _, _| {},
        );
        push("DITHERED TUNING", -1, "", None);
    }
}
pub fn open() {
    advanced(1, 1, "");
}
pub fn finish(label: &str) {
    advanced(8, 1, label);
    menu::play(|| settings_ui_open());
}
pub fn save_default() {
    open();
    plain(1, "ACTIVE: Default");
    plain(3, "SAVED AS User 1");
    finish("");
}
pub fn tuning(choice: i32, dir: i32, expected: &'static str) {
    menu::expect("GRAYSCALE TUNING", choice, dir, move |_, labels, _| {
        check(labels, expected)
    });
}
