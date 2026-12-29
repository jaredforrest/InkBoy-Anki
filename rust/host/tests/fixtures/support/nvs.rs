use std::ffi::c_char;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Entry {
    pub kind: u32,
    pub size: usize,
    pub data: [u8; 64],
}
unsafe extern "C" {
    pub fn host_fakes_reset();
    pub fn host_nvs_find(space: *const c_char, key: *const c_char) -> *const Entry;
    pub fn host_nvs_seed(
        space: *const c_char,
        key: *const c_char,
        kind: u32,
        data: *const u8,
        size: usize,
    );
    pub static mut host_nvs_commits: u32;
    pub static mut host_nvs_set_error: i32;
}
