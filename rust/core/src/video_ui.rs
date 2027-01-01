//! Global and per-game video settings, including custom recovery tuning.
use crate::device_status::screen_failed;
use crate::{
    display_config::{self, DisplayConfig, GameVideo, Recovery},
    display_preset::active_preset,
    preset_ui::{preset_ui_activate, preset_ui_open},
    settings_ui::{choose, label::Label, settings_ui_save, settings_ui_save_recovery},
};
use core::{
    ffi::{CStr, c_char, c_int},
    fmt::Write,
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
    fn label(self, value: u32) -> &'static CStr {
        let label = match self.flag {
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
        };
        // SAFETY: the three display profile functions return C literals for
        // every value, including fallbacks. ON and OFF have the same lifetime.
        unsafe { CStr::from_ptr(label) }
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
fn text(label: &CStr) -> &str {
    label.to_str().unwrap_or("")
}
fn notice(line1: &CStr, line2: &CStr) {
    // SAFETY: the two borrowed C strings outlive the modal notice and its static settings title.
    unsafe {
        menu_notice(c"SETTINGS ERROR".as_ptr(), line1.as_ptr(), line2.as_ptr());
    }
}
fn rows(config: &DisplayConfig) -> ([Setting; 4], usize) {
    let count = if config.mode == 1 {
        // SAFETY: the borrowed profile is only tested for null while config remains live.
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

mod global;
use global::{change_global, dither_settings, save_global};
mod game;
pub use game::video_ui_open_game;
mod recovery;
use recovery::recovery_settings;
mod display;
pub use display::video_ui_open;
