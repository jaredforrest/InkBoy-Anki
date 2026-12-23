//! Display preset menu and atomic preset activation.
use crate::{
    display_config::{display_config_get, display_config_set},
    display_preset::{
        Preset, display_preset_active, display_preset_active_is_user, display_preset_active_label,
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
    fn screen_failed() -> bool;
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
    unsafe { CStr::from_ptr(p.name.as_ptr()) }
        .to_str()
        .unwrap_or("")
}
fn notice(title: &CStr, line1: &CStr, line2: &CStr) {
    unsafe {
        menu_notice(title.as_ptr(), line1.as_ptr(), line2.as_ptr());
    }
}
fn confirm(title: &CStr, question: &CStr, action: &CStr) -> bool {
    unsafe { menu_confirm(title.as_ptr(), question.as_ptr(), action.as_ptr()) }
}
/// # Safety
/// Preset must reference a valid initialized preset.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn preset_ui_activate(preset: *const Preset, modified: bool) -> c_int {
    let Some(preset) = (unsafe { preset.as_ref() }) else {
        return 0x102;
    };
    if preset.mode == 1 {
        return unsafe { gray_settings_ui_activate(preset, modified) };
    }
    let status = unsafe { display_preset_set_active(preset, modified) };
    if status != 0 {
        return status;
    }
    let mut config = display_config_get();
    config.dither_black_pulses = preset.black_pulses;
    config.dither_white_pulses = preset.white_pulses;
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
    if unsafe { preset_ui_activate(preset, modified) } != 0 {
        notice(
            c"PRESET ERROR",
            c"COULD NOT APPLY PRESET",
            c"PREVIOUS SETTINGS KEPT",
        );
        return false;
    }
    #[cfg(target_arch = "xtensa")]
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
fn load(mode: u32, status: &mut Label) {
    let mut entries = MaybeUninit::<[Entry; 16]>::uninit();
    let mut count = 0;
    let result = unsafe { preset_store_list(mode, entries.as_mut_ptr().cast(), &mut count) };
    if result != 0 {
        report(result, None, false);
        count = 0;
    }
    let mut items = [ptr::null(); 18];
    items[0] = c"DEFAULT".as_ptr();
    let entries = entries.as_mut_ptr().cast::<Entry>();
    for i in 0..count as usize {
        items[i + 1] = unsafe { (*entries.add(i)).name.as_ptr() };
    }
    items[count as usize + 1] = c"\x1bBACK".as_ptr();
    let mut subtitle = Label::new();
    let _ = write!(subtitle, "{count} SAVED PRESETS ON CARD");
    let mut selected = 0;
    let choice = unsafe {
        menu_choose(
            c"LOAD PRESET".as_ptr(),
            subtitle.ptr(),
            items.as_ptr(),
            count + 2,
            &mut selected,
            ptr::null_mut(),
        )
    };
    if choice < 0 || choice as u32 > count {
        return;
    }
    let Some(default) = (unsafe { display_preset_default(mode).as_ref() }) else {
        return;
    };
    let mut preset = *default;
    if choice > 0 {
        let entry = unsafe { &*entries.add(choice as usize - 1) };
        let result = unsafe { preset_store_load(mode, entry.file.as_ptr(), &mut preset) };
        if result != 0 {
            report(
                result,
                Some(unsafe { CStr::from_ptr(entry.file.as_ptr()) }),
                false,
            );
            return;
        }
    }
    if activate(&preset, false) {
        let _ = write!(status, "LOADED {}", name(&preset));
    }
}
fn save_new(mode: u32, status: &mut Label) {
    let mut saved = MaybeUninit::<Preset>::uninit();
    let result = unsafe { preset_store_save_new(display_preset_active(mode), saved.as_mut_ptr()) };
    if result != 0 {
        report(result, None, true);
        return;
    }
    let saved = unsafe { saved.assume_init() };
    if activate(&saved, false) {
        let _ = write!(status, "SAVED AS {}", name(&saved));
    }
}
fn save_over(mode: u32, status: &mut Label) {
    let Some(preset) = (unsafe { display_preset_active(mode).as_ref() }).copied() else {
        return;
    };
    let mut question = Label::new();
    let _ = write!(question, "OVERWRITE {}?", name(&preset));
    if !confirm(
        c"SAVE PRESET",
        unsafe { CStr::from_ptr(question.ptr()) },
        c"OVERWRITE",
    ) {
        return;
    }
    let result = unsafe { preset_store_overwrite(&preset) };
    if result != 0 {
        report(result, None, true);
        return;
    }
    if activate(&preset, false) {
        let _ = write!(status, "SAVED {}", name(&preset));
    }
}
fn restore(mode: u32, status: &mut Label) {
    if !confirm(
        c"RESTORE DEFAULT",
        c"REPLACE CURRENT SETTINGS?",
        c"RESTORE DEFAULT",
    ) {
        return;
    }
    if let Some(preset) = unsafe { display_preset_default(mode).as_ref() } {
        if activate(preset, false) {
            let _ = write!(status, "RESTORED DEFAULT");
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn preset_ui_open() {
    let mut selected = 0;
    let mut status = Label::new();
    while !unsafe { screen_failed() } {
        let mode = display_config_get().mode;
        let mut subtitle = Label::new();
        if status.used == 0 {
            let mut label = [0; 23];
            unsafe {
                display_preset_active_label(mode, label.as_mut_ptr(), label.len());
            }
            let _ = write!(
                subtitle,
                "ACTIVE: {}",
                unsafe { CStr::from_ptr(label.as_ptr()) }
                    .to_str()
                    .unwrap_or("")
            );
        } else {
            let _ = write!(
                subtitle,
                "{}",
                unsafe { CStr::from_ptr(status.ptr()) }
                    .to_str()
                    .unwrap_or("")
            );
        }
        let mut items = [
            c"LOAD PRESET".as_ptr(),
            c"SAVE AS NEW".as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
        ];
        let mut actions = [0, 1, 0, 0, 0];
        let mut count = 2;
        if display_preset_active_is_user(mode) && display_preset_active_modified(mode) {
            items[count] = c"SAVE".as_ptr();
            actions[count] = 2;
            count += 1;
        }
        items[count] = c"RESTORE DEFAULT".as_ptr();
        actions[count] = 3;
        count += 1;
        items[count] = c"\x1bBACK".as_ptr();
        actions[count] = 4;
        count += 1;
        let choice = unsafe {
            menu_choose(
                c"PRESET".as_ptr(),
                subtitle.ptr(),
                items.as_ptr(),
                count as u32,
                &mut selected,
                ptr::null_mut(),
            )
        };
        if choice < 0 || choice as usize >= count || actions[choice as usize] == 4 {
            return;
        }
        status.reset();
        match actions[choice as usize] {
            0 => load(mode, &mut status),
            1 => save_new(mode, &mut status),
            2 => save_over(mode, &mut status),
            _ => restore(mode, &mut status),
        }
    }
}
