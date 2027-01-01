//! Display preset menu and atomic preset activation.
use crate::device_status::screen_failed;
use crate::{
    display_config::{display_config_get, display_config_set},
    display_preset::{
        Preset, active_preset, display_preset_active_is_user, display_preset_active_label,
        display_preset_active_modified, display_preset_default, display_preset_set_active,
    },
    preset_store::{
        Entry, preset_store_list, preset_store_load, preset_store_overwrite, preset_store_save_new,
    },
};
use core::{
    ffi::{CStr, c_char, c_int},
    fmt::{self, Write},
    mem::MaybeUninit,
    ptr,
};
unsafe extern "C" {
    fn gray_settings_ui_activate(preset: *const Preset, modified: bool) -> c_int;
    fn menu_notice(title: *const c_char, line1: *const c_char, line2: *const c_char);
    fn menu_choose(
        title: *const c_char,
        subtitle: *const c_char,
        items: *const *const c_char,
        count: u32,
        selected: *mut u32,
        direction: *mut c_int,
    ) -> c_int;
    fn menu_confirm(title: *const c_char, question: *const c_char, action: *const c_char) -> bool;
    #[cfg(target_arch = "xtensa")]
    fn esp_log_write(level: c_int, tag: *const c_char, format: *const c_char, ...);
    #[cfg(not(target_arch = "xtensa"))]
    fn host_log(level: c_char, tag: *const c_char, format: *const c_char, ...);
}
struct Label {
    bytes: [u8; 33],
    used: usize,
}
impl Label {
    fn new() -> Self {
        Self {
            bytes: [0; 33],
            used: 0,
        }
    }
    fn ptr(&self) -> *const c_char {
        self.bytes.as_ptr().cast()
    }
    fn as_c_str(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.bytes).unwrap_or(c"")
    }
    fn reset(&mut self) {
        self.bytes[0] = 0;
        self.used = 0;
    }
}
impl Write for Label {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let n = text.len().min(32 - self.used);
        self.bytes[self.used..self.used + n].copy_from_slice(&text.as_bytes()[..n]);
        self.used += n;
        self.bytes[self.used] = 0;
        Ok(())
    }
}
fn name(p: &Preset) -> &str {
    // SAFETY: The name lives inside the preset and a terminator is required within that field.
    if !p.name.contains(&0) { return ""; }
    unsafe { CStr::from_ptr(p.name.as_ptr()) }
        .to_str()
        .unwrap_or("")
}
fn notice(title: &CStr, line1: &CStr, line2: &CStr) {
    // SAFETY: The three borrowed C strings remain live until the notice returns.
    unsafe {
        menu_notice(title.as_ptr(), line1.as_ptr(), line2.as_ptr());
    }
}
fn confirm(title: &CStr, question: &CStr, action: &CStr) -> bool {
    // SAFETY: The confirmation runs synchronously with retained title, question and action strings.
    unsafe { menu_confirm(title.as_ptr(), question.as_ptr(), action.as_ptr()) }
}
/// # Safety
/// Preset must reference a valid initialized preset.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn preset_ui_activate(preset: *const Preset, modified: bool) -> c_int {
    // SAFETY: The ABI caller supplies an initialized preset or null for rejection.
    let Some(preset) = (unsafe { preset.as_ref() }) else {
        return 0x102;
    };
    if preset.mode == 1 {
        // SAFETY: The gray activation path borrows this checked preset for the synchronous settings update.
        return unsafe { gray_settings_ui_activate(preset, modified) };
    }
    // SAFETY: The computed settings and name remain in the borrowed preset until persistence finishes.
    let status = unsafe { display_preset_set_active(preset, modified) };
    if status != 0 {
        return status;
    }
    let mut config = display_config_get();
    config.dither_black_pulses = preset.black_pulses;
    config.dither_white_pulses = preset.white_pulses;
    // SAFETY: The validated config remains live as the driver copies its values.
    unsafe {
        display_config_set(&config);
    }
    0
}
fn report(status: u32, file: Option<&CStr>, saving: bool) {
    match status {
        1 => notice(
            c"NO SD CARD",
            c"INSERT A CARD FOR PRESETS",
            c"NOTHING WAS CHANGED",
        ),
        5 => notice(
            c"PRESETS FULL",
            c"16 PRESETS MAX PER MODE",
            c"DELETE A FILE FROM THE CARD",
        ),
        4 => notice(
            c"FILE MISSING",
            c"PRESET FILE NOT ON THE CARD",
            c"USE SAVE AS NEW",
        ),
        3 => notice(
            c"INVALID PRESET",
            c"FILE CANNOT BE USED",
            file.unwrap_or(c"CHECK THE JSON FILE"),
        ),
        _ if saving => notice(
            c"SAVE FAILED",
            c"COULD NOT WRITE TO THE CARD",
            c"PRESET WAS NOT SAVED",
        ),
        _ => notice(
            c"SD CARD ERROR",
            c"COULD NOT READ THE CARD",
            c"NOTHING WAS CHANGED",
        ),
    }
}
fn activate(preset: &Preset, modified: bool) -> bool {
    // SAFETY: The referenced preset is initialized and retained across synchronous activation.
    if unsafe { preset_ui_activate(preset, modified) } != 0 {
        notice(
            c"PRESET ERROR",
            c"COULD NOT APPLY PRESET",
            c"PREVIOUS SETTINGS KEPT",
        );
        return false;
    }
    #[cfg(target_arch = "xtensa")]
    // SAFETY: Activation validated the terminated name and the unsigned arguments match the target log format.
    unsafe {
        esp_log_write(
            3,
            c"player".as_ptr(),
            c"PLAYER_PRESET,mode,%u,name,%s,modified,%u\n".as_ptr(),
            preset.mode,
            preset.name.as_ptr(),
            u32::from(modified),
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: The host format reads a validated name between two unsigned values.
    unsafe {
        host_log(
            b'I' as c_char,
            c"player".as_ptr(),
            c"PLAYER_PRESET,mode,%u,name,%s,modified,%u".as_ptr(),
            preset.mode,
            preset.name.as_ptr(),
            u32::from(modified),
        );
    }
    true
}

mod actions;
mod menu;
pub use menu::preset_ui_open;
