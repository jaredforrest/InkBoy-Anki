#[path = "empty_preset.rs"]
mod empty_preset;
use crate::fake_game_storage::{fake_storage, fake_storage_reset};
use inkboy_core::{display_preset::*, preset_json::*};
use std::{
    env,
    ffi::{CStr, c_char},
    fs,
    path::PathBuf,
};

pub const D: u32 = 0;
pub const G: u32 = 1;
unsafe extern "C" {
    fn host_fakes_reset();
}
pub fn begin() {
    // SAFETY: Reset the private card before storing a terminated relative root in its fixed array.
    unsafe {
        host_fakes_reset();
        fake_storage_reset();
        fake_storage.root[0] = 46;
        fake_storage.root[1] = 0;
    }
    env::set_current_dir(env::var_os("HOST_TEST_DIR").unwrap()).unwrap();
}
pub fn remove_card() {
    // SAFETY: The scenario injects mount failure between synchronous file operations.
    unsafe {
        fake_storage.mount_error = -1;
    }
}
pub fn path(mode: u32, file: &str) -> PathBuf {
    PathBuf::from("inkboy/presets")
        .join(match mode {
            D => "dithered",
            G => "grayscale",
            _ => panic!(),
        })
        .join(file)
}
pub fn text(buf: &[c_char]) -> &str {
    // SAFETY: c_char and u8 share size and alignment and the slice retains the input lifetime.
    let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast(), buf.len()) };
    CStr::from_bytes_until_nul(bytes).unwrap().to_str().unwrap()
}
pub fn encode(p: &Preset) -> Vec<u8> {
    let mut buf = vec![0; 2048];
    let mut len = 0;
    assert!(unsafe { preset_json_encode(p, buf.as_mut_ptr(), buf.len(), &mut len) });
    buf.truncate(len);
    buf
}
pub fn read(mode: u32, file: &str) -> Preset {
    let mut data = fs::read(path(mode, file)).unwrap();
    let len = data.len();
    assert!(len <= 8192);
    data.push(0);
    // SAFETY: The input has an extra terminator and the writable preset is distinct from the JSON.
    unsafe {
        let mut p = empty_preset::EMPTY;
        assert_eq!(
            preset_json_decode(data.as_ptr().cast(), len, mode, &mut p),
            0
        );
        p
    }
}
