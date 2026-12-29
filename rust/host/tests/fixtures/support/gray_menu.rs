//! Exercise the profile ABI with independent, byte-aligned host plan types.
use crate::{fake_gray_backend::fake_gray_reset, fake_menu::fake_menu_notices};
use inkboy_core::{
    display_preset::{Preset, display_preset_default},
    gray_plan::{Adaptive, Config},
    gray_profile::gray_profile_nvs_get,
    gray_settings_ui::{gray_profile_current, inkboy_test_gray_profile_seed},
};
use std::{
    ffi::{CStr, c_char},
    mem::transmute,
};
#[path = "menu_script.rs"]
mod menu;
pub use menu::play;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct Profile {
    pub version: u8,
    pub tuning: Config,
    pub strength: u8,
    pub immediate: u8,
    pub holds: [u8; 2],
    pub adaptive: Adaptive,
}
const _: () = assert!(size_of::<Profile>() == 38 && align_of::<Profile>() == 1);

// All 38 bytes in either representation are integers, with no padding
// or invalid bit patterns. The preset stores these same bytes on disk.
impl From<[u8; 38]> for Profile {
    fn from(bytes: [u8; 38]) -> Self {
        unsafe { transmute(bytes) }
    }
}
impl From<Profile> for [u8; 38] {
    fn from(p: Profile) -> Self {
        unsafe { transmute(p) }
    }
}
pub fn current() -> Profile {
    unsafe { transmute(gray_profile_current()) }
}
pub fn seed(profile: Profile) {
    inkboy_test_gray_profile_seed(unsafe { transmute(profile) })
}

type Text = *const c_char;
unsafe extern "C" {
    fn host_fakes_reset();
    fn nvs_open(space: Text, mode: i32, handle: *mut u32) -> i32;
    fn nvs_close(handle: u32);
    pub static mut host_nvs_commits: u32;
    pub static mut host_nvs_commit_error: i32;
    fn host_log_count(message: Text) -> u32;
}
pub fn logs(message: &CStr) -> u32 {
    unsafe { host_log_count(message.as_ptr()) }
}
pub fn commits() -> u32 {
    unsafe { host_nvs_commits }
}
pub fn notices() -> u32 {
    unsafe { fake_menu_notices }
}
pub fn default_preset() -> Preset {
    unsafe { *display_preset_default(1) }
}
pub fn reset() {
    unsafe { host_fakes_reset() };
    fake_gray_reset();
}
pub fn stored() -> Profile {
    let mut handle = 0;
    let mut bytes = [0; 38];
    unsafe {
        assert_eq!(nvs_open(c"inkboy".as_ptr(), 0, &mut handle), 0);
        let status = gray_profile_nvs_get(handle, c"g_values".as_ptr(), &mut bytes);
        nvs_close(handle);
        assert_eq!(status, 0);
    }
    bytes.into()
}
pub fn push(title: &'static str, count: usize, choice: i32, direction: i32) {
    assert!(choice < 0 || (choice as usize) < count);
    menu::expect(title, choice, direction, move |_, items, _| {
        assert_eq!(items.len(), count)
    })
}
pub fn label(title: &'static str, count: usize, choice: i32, row: usize, text: &'static str) {
    menu::expect(title, choice, 1, move |_, items, _| {
        assert_eq!(items.len(), count);
        assert_eq!(items[row], text);
    })
}
