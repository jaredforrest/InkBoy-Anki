use inkboy_core::screen_draw::*;
use std::{ffi::CStr, fs, io::Write, path::PathBuf};

type Frame = [u8; 5000];

fn save(name: &str, frame: &Frame) {
    let Some(folder) = std::env::var_os("INKBOY_UI_IMAGES") else {
        return;
    };
    let mut output = b"P2\n200 200\n255\n".to_vec();
    for byte in frame {
        for bit in (0..8).rev() {
            write!(output, "{} ", if byte & (1 << bit) != 0 { 255 } else { 0 }).unwrap();
        }
    }
    fs::write(PathBuf::from(folder).join(format!("{name}.pgm")), output).unwrap();
}

fn menu<const N: usize>(title: &CStr, subtitle: &CStr, items: [&CStr; N], selected: u32) -> Frame {
    let mut frame = [0; 5000];
    let labels = items.map(CStr::as_ptr);
    // SAFETY: The N live C labels and titles are separate from the 5000-byte output frame.
    unsafe {
        screen_draw_rows(
            &mut frame,
            title.as_ptr(),
            subtitle.as_ptr(),
            inkboy_core::menu_transfer::MenuRows::prefix(labels.as_ptr(), N as u32),
            selected,
        )
    };
    frame
}

fn examples() {
    let video = [
        c"MODE: FAST GRAYSCALE",
        c"BORDER: FILL SCREEN",
        c"GRAPHICS: QUALITY *",
        c"SCENE REFRESH: ON *",
        c"USE GLOBAL SETTINGS",
    ];
    save("video", &menu(c"", c"", video, 2));
    let graphics = [
        c"GLOBAL: BALANCED",
        c"QUALITY",
        c"BALANCED",
        c"PERFORMANCE",
        c"CUSTOM",
    ];
    save("graphics", &menu(c"", c"", graphics, 1));
    let recovery = [
        c"BLACK PULSES: 2",
        c"LIGHT RETURN: 2.5",
        c"DARK RETURN: 1",
        c"GROUPS: 8",
        c"TILE SIZE: 8",
        c"PATH MEMORY: 1 SEC",
        c"RESET TO BALANCED",
    ];
    save("recovery", &menu(c"", c"", recovery, 1));
    let adjust = [c"INCREASE".as_ptr(), c"DECREASE".as_ptr()];
    let mut value = [0; 5000];
    // SAFETY: The adjustment labels outlive drawing into the local full-size frame.
    unsafe { screen_draw_value_menu(&mut value, c"BLACK PULSES: 8".as_ptr(), adjust.as_ptr(), 1) };
    save("value", &value);
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let items = [c"DISPLAY", c"CONTROLLER", c"SOUND", c"FPS"];
    let first = menu(c"SETTINGS / FAST GRAYSCALE", c"A CHOOSE / B BACK", items, 0);
    assert_eq!(first, menu(c"IGNORED", c"IGNORED", items, 0));
    assert!(
        first[..40 * 25]
            .iter()
            .chain(&first[160 * 25..])
            .all(|&v| v == 255)
    );
    save("settings", &first);
    assert_ne!(first, menu(c"", c"", items, 1));
    let home = [
        c"RESUME GAME",
        c"VIDEO SETTINGS",
        c"GAMES",
        c"SETTINGS",
        c"POWER OFF",
    ];
    save("home", &menu(c"HOME", c"GAME NAME", home, 0));
    for status in 0..=6 {
        let mut frame = menu(c"HOME", c"", home, 0);
        let before = frame;
        // SAFETY: The exclusive frame has storage for the complete status overlay.
        unsafe { screen_draw_controller_status(&mut frame, status) };
        assert_ne!(frame, before);
        assert_eq!(frame[30 * 25..], before[30 * 25..]);
        save(&format!("controller-{status}"), &frame);
    }
    examples();
    0
}
