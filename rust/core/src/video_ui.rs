//! Global and per-game video settings, including custom recovery tuning.
use crate::{
    display_config::{self, DisplayConfig, GameVideo, Recovery},
    display_preset::display_preset_active,
    preset_ui::{preset_ui_activate, preset_ui_open},
    settings_ui::{settings_ui_save, settings_ui_save_recovery},
};
use core::{
    ffi::{CStr, c_char, c_int},
    fmt::{self, Write},
    ptr,
};

unsafe extern "C" {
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
    fn screen_failed() -> bool;
    fn gray_settings_ui_open();
    fn gray_settings_ui_transition_test();
    fn game_session_set_video(video: *const GameVideo) -> c_int;
    fn game_session_name() -> *const c_char;
    #[cfg(feature = "gdem")]
    fn gdem_darkness_name(value: u32) -> *const c_char;
    #[cfg(feature = "gdem")]
    fn gdem_darkness() -> u32;
    #[cfg(feature = "gdem")]
    fn gdem_darkness_save(value: u32) -> bool;
    #[cfg(target_arch = "xtensa")]
    fn esp_log_write(level: c_int, tag: *const c_char, format: *const c_char, ...);
    #[cfg(not(target_arch = "xtensa"))]
    fn host_log(level: c_char, tag: *const c_char, format: *const c_char, ...);
}
#[derive(Clone, Copy)]
struct Setting {
    name: &'static CStr,
    title: &'static CStr,
    key: &'static CStr,
    flag: u32,
    count: u32,
}
const MODE: Setting = Setting {
    name: c"MODE",
    title: c"DISPLAY MODE",
    key: c"display_mode",
    flag: 1,
    count: 3,
};
const BORDER: Setting = Setting {
    name: c"BORDER",
    title: c"GAME BORDER",
    key: c"border",
    flag: 2,
    count: if cfg!(feature = "gdem") { 2 } else { 4 },
};
const GRAPHICS: Setting = Setting {
    name: c"GRAPHICS",
    title: c"GRAPHICS",
    key: c"graphics",
    flag: 4,
    count: 4,
};
const SCENE: Setting = Setting {
    name: c"SCENE REFRESH",
    title: c"SCENE REFRESH",
    key: c"scene_refresh",
    flag: 8,
    count: 2,
};
impl Setting {
    fn label(self, value: u32) -> *const c_char {
        match self.flag {
            1 => display_config::display_config_mode_label(value),
            2 => display_config::display_config_border_name(value),
            4 => display_config::display_config_graphics_name(value),
            _ => {
                if value != 0 {
                    c"ON".as_ptr()
                } else {
                    c"OFF".as_ptr()
                }
            }
        }
    }
    fn value(self, c: &DisplayConfig) -> u32 {
        match self.flag {
            1 => c.mode,
            2 => c.border,
            4 => c.graphics,
            _ => u32::from(c.scene_refresh),
        }
    }
    fn assign(self, c: &mut DisplayConfig, value: u32) {
        match self.flag {
            1 => c.mode = value,
            2 => c.border = value,
            4 => c.graphics = value,
            _ => c.scene_refresh = value != 0,
        }
    }
    fn choices(self, c: &DisplayConfig) -> usize {
        (self.count - u32::from(self.flag == 4 && !c.custom_saved)) as usize
    }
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
        let len = text.len().min(39 - self.used);
        self.bytes[self.used..self.used + len].copy_from_slice(&text.as_bytes()[..len]);
        self.used += len;
        self.bytes[self.used] = 0;
        Ok(())
    }
}
fn text(ptr: *const c_char) -> &'static str {
    unsafe { CStr::from_ptr(ptr) }.to_str().unwrap_or("")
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
fn notice(line1: &CStr, line2: &CStr) {
    unsafe {
        menu_notice(c"SETTINGS ERROR".as_ptr(), line1.as_ptr(), line2.as_ptr());
    }
}
fn rows(config: &DisplayConfig) -> ([Setting; 4], usize) {
    let count = if config.mode == 1 {
        if unsafe { display_config::display_config_recovery(config) }.is_null() {
            3
        } else {
            4
        }
    } else {
        2
    };
    ([MODE, BORDER, GRAPHICS, SCENE], count)
}
fn save_global(setting: Setting, value: u32) -> bool {
    let mut next = display_config::display_config_get();
    let previous = setting.value(&next);
    if value == previous {
        return true;
    }
    if unsafe { settings_ui_save(setting.key.as_ptr(), value as u8, previous as u8) } != 0 {
        notice(c"COULD NOT SAVE SETTING", c"PREVIOUS VALUE KEPT");
        return false;
    }
    setting.assign(&mut next, value);
    unsafe {
        display_config::display_config_set(&next);
    }
    #[cfg(target_arch = "xtensa")]
    unsafe {
        esp_log_write(
            3,
            c"player".as_ptr(),
            c"PLAYER_SETTINGS,%s,%u\n".as_ptr(),
            setting.key.as_ptr(),
            value,
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    unsafe {
        host_log(
            b'I' as c_char,
            c"player".as_ptr(),
            c"PLAYER_SETTINGS,%s,%u".as_ptr(),
            setting.key.as_ptr(),
            value,
        );
    }
    true
}
fn change_global(setting: Setting) {
    let config = display_config::display_config_get();
    let mut selected = setting.value(&config);
    if setting.count == 2 {
        save_global(setting, u32::from(selected == 0));
        return;
    }
    let count = setting.choices(&config);
    let items: [*const c_char; 4] = core::array::from_fn(|i| setting.label(i as u32));
    let choice = choose(
        setting.title,
        &items[..count],
        &mut selected,
        ptr::null_mut(),
    );
    if choice >= 0 {
        save_global(setting, choice as u32);
    }
}
fn dither_settings() {
    let mut selected = 0;
    while !unsafe { screen_failed() } {
        let config = display_config::display_config_get();
        let mut black = Label::new();
        let mut white = Label::new();
        let _ = write!(black, "BLACK PULSES: {}", config.dither_black_pulses);
        let _ = write!(white, "WHITE PULSES: {}", config.dither_white_pulses);
        let mut direction = 1;
        let choice = choose(
            c"DITHERED TUNING",
            &[black.ptr(), white.ptr()],
            &mut selected,
            &mut direction,
        );
        if choice < 0 {
            return;
        }
        let Some(mut next) = (unsafe { display_preset_active(0).as_ref() }).copied() else {
            return;
        };
        let value = if choice == 0 {
            &mut next.black_pulses
        } else {
            &mut next.white_pulses
        };
        *value = 1 + ((*value - 1 + if direction > 0 { 1 } else { 7 }) % 8);
        if unsafe { preset_ui_activate(&next, true) } != 0 {
            notice(c"COULD NOT SAVE PULSES", c"PREVIOUS VALUE KEPT");
        } else {
            #[cfg(target_arch = "xtensa")]
            unsafe {
                esp_log_write(
                    3,
                    c"player".as_ptr(),
                    c"PLAYER_DITHER_SETTINGS,black,%u,white,%u\n".as_ptr(),
                    u32::from(next.black_pulses),
                    u32::from(next.white_pulses),
                );
            }
            #[cfg(not(target_arch = "xtensa"))]
            unsafe {
                host_log(
                    b'I' as c_char,
                    c"player".as_ptr(),
                    c"PLAYER_DITHER_SETTINGS,black,%u,white,%u".as_ptr(),
                    u32::from(next.black_pulses),
                    u32::from(next.white_pulses),
                );
            }
        }
    }
}
struct Tuning {
    name: &'static CStr,
    values: &'static [u8],
    labels: &'static [&'static CStr],
}
const TUNING: [Tuning; 6] = [
    Tuning {
        name: c"BLACK PULSES",
        values: if cfg!(feature = "gdem") {
            &[1, 2, 4, 6]
        } else {
            &[1, 2, 4]
        },
        labels: if cfg!(feature = "gdem") {
            &[c"1", c"2", c"4", c"6"]
        } else {
            &[c"1", c"2", c"4"]
        },
    },
    Tuning {
        name: c"LIGHT RETURN",
        values: &[4, 5, 6, 7, 8],
        labels: &[c"2", c"2.5", c"3", c"3.5", c"4"],
    },
    Tuning {
        name: c"DARK RETURN",
        values: &[2, 3, 4],
        labels: &[c"1", c"1.5", c"2"],
    },
    Tuning {
        name: c"GROUPS",
        values: &[2, 4, 8, 16],
        labels: &[c"2", c"4", c"8", c"16"],
    },
    Tuning {
        name: c"TILE SIZE",
        values: &[8, 16],
        labels: &[c"8", c"16"],
    },
    Tuning {
        name: c"PATH MEMORY",
        values: &[0, 1],
        labels: &[c"1 SEC", c"UNTIL STILL"],
    },
];
fn tuning_value(t: &Recovery, row: usize) -> u8 {
    [
        t.black_pulses,
        t.light_halves,
        t.dark_halves,
        t.groups,
        t.tile_edge,
        u8::from(t.keep_paths),
    ][row]
}
fn tuning_assign(t: &mut Recovery, row: usize, value: u8) {
    match row {
        0 => t.black_pulses = value,
        1 => t.light_halves = value,
        2 => t.dark_halves = value,
        3 => t.groups = value,
        4 => t.tile_edge = value,
        _ => t.keep_paths = value != 0,
    }
}
fn tuning_index(t: &Recovery, row: usize) -> usize {
    TUNING[row]
        .values
        .iter()
        .position(|&v| v == tuning_value(t, row))
        .unwrap_or(TUNING[row].values.len() - 1)
}
fn save_custom(tuning: &Recovery) {
    let mut config = display_config::display_config_get();
    let editing = config.graphics == 3;
    if !editing
        && config.custom_saved
        && config.custom != *tuning
        && !unsafe {
            menu_confirm(
                c"CUSTOM GRAPHICS".as_ptr(),
                c"REPLACE SAVED CUSTOM?".as_ptr(),
                c"REPLACE".as_ptr(),
            )
        }
    {
        return;
    }
    let base = if editing {
        config.custom_base
    } else {
        config.graphics
    };
    if unsafe { settings_ui_save_recovery(tuning, base) } != 0 {
        notice(c"COULD NOT SAVE SETTING", c"PREVIOUS VALUE KEPT");
        return;
    }
    config.custom = *tuning;
    config.custom_base = base;
    config.custom_saved = true;
    unsafe {
        display_config::display_config_set(&config);
    }
    save_global(GRAPHICS, 3);
}
fn recovery_settings() {
    let mut selected = 0;
    while !unsafe { screen_failed() } {
        let config = display_config::display_config_get();
        let Some(tuning) = (unsafe { display_config::display_config_recovery(&config).as_ref() })
        else {
            return;
        };
        let mut labels: [Label; 7] = core::array::from_fn(|_| Label::new());
        for i in 0..6 {
            let row = &TUNING[i];
            let _ = write!(
                labels[i],
                "{}: {}",
                text(row.name.as_ptr()),
                text(row.labels[tuning_index(tuning, i)].as_ptr())
            );
        }
        let _ = write!(
            labels[6],
            "RESET TO {}",
            text(display_config::display_config_graphics_name(
                config.custom_base
            ))
        );
        let items = labels.each_ref().map(Label::ptr);
        let choice = choose(
            c"RECOVERY TUNING",
            &items[..6 + usize::from(config.graphics == 3)],
            &mut selected,
            ptr::null_mut(),
        );
        if choice < 0 {
            return;
        }
        if choice == 6 {
            if save_global(GRAPHICS, config.custom_base) {
                selected = 0;
            }
            continue;
        }
        let index = choice as usize;
        let row = &TUNING[index];
        let mut current = tuning_index(tuning, index) as u32;
        let mut options = [ptr::null(); 5];
        for (i, label) in row.labels.iter().enumerate() {
            options[i] = label.as_ptr();
        }
        let choice = choose(
            row.name,
            &options[..row.labels.len()],
            &mut current,
            ptr::null_mut(),
        );
        if choice < 0 || row.values[choice as usize] == tuning_value(tuning, index) {
            continue;
        }
        let mut next = *tuning;
        tuning_assign(&mut next, index, row.values[choice as usize]);
        save_custom(&next);
    }
}
fn advanced() {
    let mut selected = 0;
    while !unsafe { screen_failed() } {
        let config = display_config::display_config_get();
        let gray = config.mode == 1;
        let mut active = [0; 23];
        unsafe {
            crate::display_preset::display_preset_active_label(
                config.mode,
                active.as_mut_ptr(),
                active.len(),
            );
        }
        let mut preset = Label::new();
        let _ = write!(preset, "PANEL PRESET: {}", text(active.as_ptr()));
        let items = [
            preset.ptr(),
            c"PANEL TUNING".as_ptr(),
            c"TRANSITION TEST".as_ptr(),
            c"RECOVERY TUNING".as_ptr(),
        ];
        let count = if !gray {
            2
        } else if unsafe { display_config::display_config_recovery(&config) }.is_null() {
            3
        } else {
            4
        };
        match choose(
            c"ADVANCED DISPLAY",
            &items[..count],
            &mut selected,
            ptr::null_mut(),
        ) {
            c if c < 0 => return,
            0 => preset_ui_open(),
            1 if gray => unsafe { gray_settings_ui_open() },
            1 => dither_settings(),
            2 => unsafe { gray_settings_ui_transition_test() },
            _ => recovery_settings(),
        }
    }
}
#[cfg(feature = "gdem")]
fn darkness() {
    let items: [*const c_char; 5] =
        core::array::from_fn(|i| unsafe { gdem_darkness_name(i as u32) });
    let mut selected = unsafe { gdem_darkness() };
    let choice = choose(c"DARKNESS", &items, &mut selected, ptr::null_mut());
    if choice >= 0 && !unsafe { gdem_darkness_save(choice as u32) } {
        notice(c"COULD NOT SAVE SETTING", c"PREVIOUS VALUE KEPT");
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn video_ui_open() {
    let mut selected = 0;
    while !unsafe { screen_failed() } {
        let config = display_config::display_config_get();
        let (rows, count) = rows(&config);
        let mut labels: [Label; 5] = core::array::from_fn(|_| Label::new());
        let mut items = [ptr::null(); 6];
        for i in 0..count {
            let _ = write!(
                labels[i],
                "{}: {}",
                text(rows[i].name.as_ptr()),
                text(rows[i].label(rows[i].value(&config)))
            );
            items[i] = labels[i].ptr();
        }
        let mut shown = count;
        if config.mode != 2 {
            #[cfg(feature = "gdem")]
            {
                let _ = write!(
                    labels[4],
                    "DARKNESS: {}",
                    text(unsafe { gdem_darkness_name(gdem_darkness()) })
                );
                items[shown] = labels[4].ptr();
                shown += 1;
            }
            items[shown] = c"ADVANCED".as_ptr();
            shown += 1;
        }
        let choice = choose(c"DISPLAY", &items[..shown], &mut selected, ptr::null_mut());
        if choice < 0 {
            return;
        }
        if (choice as usize) < count {
            change_global(rows[choice as usize]);
        } else if choice as usize + 1 == shown {
            advanced();
        } else {
            #[cfg(feature = "gdem")]
            darkness();
        }
    }
}
fn save_game(video: &GameVideo) {
    if unsafe { game_session_set_video(video) } != 0 {
        notice(c"COULD NOT SAVE TO THE CARD", c"PREVIOUS VALUE KEPT");
    }
}
fn change_game(setting: Setting) {
    let global = display_config::display_config_get();
    let config = display_config::display_config_for_game();
    let mut video = display_config::display_config_game_video();
    let mut inherit = Label::new();
    let _ = write!(
        inherit,
        "GLOBAL: {}",
        text(setting.label(setting.value(&global)))
    );
    let mut items = [ptr::null(); 5];
    items[0] = inherit.ptr();
    let count = setting.choices(&global);
    for i in 0..count {
        items[i + 1] = setting.label(i as u32);
    }
    let mut selected = if video.overrides & setting.flag != 0 {
        setting.value(&config) + 1
    } else {
        0
    };
    let choice = choose(
        setting.title,
        &items[..count + 1],
        &mut selected,
        ptr::null_mut(),
    );
    if choice < 0 {
        return;
    }
    if choice == 0 {
        video.overrides &= !setting.flag;
    } else {
        let mut next = config;
        setting.assign(&mut next, choice as u32 - 1);
        video = GameVideo {
            overrides: video.overrides | setting.flag,
            mode: next.mode,
            border: next.border,
            graphics: next.graphics,
            scene_refresh: next.scene_refresh,
        };
    }
    save_game(&video);
}
#[unsafe(no_mangle)]
pub extern "C" fn video_ui_open_game() {
    let mut selected = 0;
    while !unsafe { screen_failed() } {
        let config = display_config::display_config_for_game();
        let overrides = display_config::display_config_game_video().overrides;
        let (rows, count) = rows(&config);
        let mut labels: [Label; 4] = core::array::from_fn(|_| Label::new());
        let mut items = [ptr::null(); 5];
        for i in 0..count {
            let _ = write!(
                labels[i],
                "{}: {}{}",
                text(rows[i].name.as_ptr()),
                text(rows[i].label(rows[i].value(&config))),
                if overrides & rows[i].flag != 0 {
                    " *"
                } else {
                    ""
                }
            );
            items[i] = labels[i].ptr();
        }
        items[count] = c"USE GLOBAL SETTINGS".as_ptr();
        let choice = unsafe {
            menu_choose(
                c"VIDEO SETTINGS".as_ptr(),
                game_session_name(),
                items.as_ptr(),
                count as u32 + u32::from(overrides != 0),
                &mut selected,
                ptr::null_mut(),
            )
        };
        if choice < 0 {
            return;
        }
        if (choice as usize) < count {
            change_game(rows[choice as usize]);
            continue;
        }
        save_game(&GameVideo::default());
        selected = 0;
    }
}
