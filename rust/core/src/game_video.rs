//! Per-game video overrides and the existing JSON file format.
use crate::{
    display_config::GameVideo,
    journal::errno,
    review_record::{Json, RawJson, cJSON_GetStringValue},
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    fmt::{self, Write},
    ptr, slice,
};

const MODES: [&str; 3] = ["dithered", "grayscale", "standard"];
const BORDERS: [&str; 4] = ["black-logo", "white", "white-logo", "fill"];
const GRAPHICS: [&str; 4] = ["quality", "balanced", "performance", "custom"];
unsafe extern "C" {
    fn cJSON_ParseWithLength(json: *const c_char, length: usize) -> RawJson;
    fn cJSON_IsBool(json: RawJson) -> c_int;
    fn cJSON_IsTrue(json: RawJson) -> c_int;
    fn game_storage_video_path(game: *const c_void, path: *mut c_char) -> bool;
    fn rom_file_read_upto(
        path: *const c_char,
        buffer: *mut u8,
        capacity: usize,
        length: *mut usize,
    ) -> c_int;
    fn save_file_replace(path: *const c_char, buffer: *const u8, length: usize) -> bool;
    fn remove(path: *const c_char) -> c_int;
}
struct Writer<'a> {
    bytes: &'a mut [u8],
    used: usize,
}
impl Write for Writer<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if text.len() >= self.bytes.len().saturating_sub(self.used) {
            return Err(fmt::Error);
        }
        self.bytes[self.used..self.used + text.len()].copy_from_slice(text.as_bytes());
        self.used += text.len();
        self.bytes[self.used] = 0;
        Ok(())
    }
}
fn encode(video: &GameVideo, json: &mut [u8]) -> Option<usize> {
    let mut writer = Writer {
        bytes: json,
        used: 0,
    };
    write!(writer, "{{\n  \"format\": \"inkboy-video-v1\"").ok()?;
    for (flag, name, choices, index) in [
        (1, "mode", MODES.as_slice(), video.mode),
        (2, "border", BORDERS.as_slice(), video.border),
        (4, "graphics", GRAPHICS.as_slice(), video.graphics),
    ] {
        if video.overrides & flag != 0 {
            write!(
                writer,
                ",\n  \"{}\": \"{}\"",
                name,
                choices.get(index as usize)?
            )
            .ok()?;
        }
    }
    if video.overrides & 8 != 0 {
        write!(writer, ",\n  \"scene_refresh\": {}", video.scene_refresh).ok()?;
    }
    write!(writer, "\n}}\n").ok()?;
    Some(writer.used)
}
/// # Safety
/// Video must be initialized, JSON writable for size bytes and length writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_video_encode(
    video: *const GameVideo,
    json: *mut u8,
    size: usize,
    length: *mut usize,
) -> bool {
    let Some(video) = (unsafe { video.as_ref() }) else {
        return false;
    };
    if json.is_null() || length.is_null() || size == 0 {
        return false;
    }
    unsafe {
        ptr::write_bytes(json, 0, size);
    }
    let Some(n) = encode(video, unsafe { slice::from_raw_parts_mut(json, size) }) else {
        return false;
    };
    unsafe {
        length.write(n);
    }
    true
}
fn read_choice(
    root: &Json,
    key: &CStr,
    choices: &[&str],
    flag: u32,
    overrides: &mut u32,
) -> Option<u32> {
    let node = root.get(key);
    if node.is_null() {
        return Some(0);
    }
    let value = unsafe { cJSON_GetStringValue(node) };
    if value.is_null() {
        return None;
    }
    let value = unsafe { CStr::from_ptr(value) }.to_bytes();
    let choice = choices.iter().position(|s| s.as_bytes() == value)?;
    *overrides |= flag;
    Some(choice as u32)
}
fn decode(json: *const c_char, length: usize) -> Option<GameVideo> {
    let root = Json::new(unsafe { cJSON_ParseWithLength(json, length) })?;
    let format = unsafe { cJSON_GetStringValue(root.get(c"format")) };
    if format.is_null() || unsafe { CStr::from_ptr(format) } != c"inkboy-video-v1" {
        return None;
    }
    let mut overrides = 0;
    let mode = read_choice(&root, c"mode", &MODES, 1, &mut overrides)?;
    let border = read_choice(&root, c"border", &BORDERS, 2, &mut overrides)?;
    let graphics = read_choice(&root, c"graphics", &GRAPHICS, 4, &mut overrides)?;
    let refresh = root.get(c"scene_refresh");
    if !refresh.is_null() {
        if unsafe { cJSON_IsBool(refresh) } == 0 {
            return None;
        }
        overrides |= 8;
    }
    Some(GameVideo {
        overrides,
        mode,
        border,
        graphics,
        scene_refresh: unsafe { cJSON_IsTrue(refresh) } != 0,
    })
}
/// # Safety
/// JSON references length readable bytes and video is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_video_decode(
    json: *const c_char,
    length: usize,
    video: *mut GameVideo,
) -> bool {
    if video.is_null() {
        return false;
    }
    unsafe {
        video.write(GameVideo::default());
    }
    if json.is_null() {
        return false;
    }
    let Some(decoded) = decode(json, length) else {
        return false;
    };
    unsafe {
        video.write(decoded);
    }
    true
}
fn log_ignored(path: *const c_char) {
    #[cfg(target_arch = "xtensa")]
    unsafe {
        unsafe extern "C" {
            fn esp_log_write(level: c_int, tag: *const c_char, format: *const c_char, ...);
        }
        esp_log_write(2, c"video".as_ptr(), c"ignoring %s\n".as_ptr(), path);
    }
    #[cfg(not(target_arch = "xtensa"))]
    unsafe {
        unsafe extern "C" {
            fn host_log(level: c_char, tag: *const c_char, format: *const c_char, ...);
        }
        host_log(
            b'W' as c_char,
            c"video".as_ptr(),
            c"ignoring %s".as_ptr(),
            path,
        );
    }
}
/// # Safety
/// Game is an initialized game entry; video is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_video_load(game: *const c_void, video: *mut GameVideo) -> c_int {
    if video.is_null() {
        return -1;
    }
    unsafe {
        video.write(GameVideo::default());
    }
    let mut path = [0; 288];
    let mut json = [0; 512];
    let mut length = 0;
    if !unsafe { game_storage_video_path(game, path.as_mut_ptr()) } {
        return 0x103;
    }
    let status =
        unsafe { rom_file_read_upto(path.as_ptr(), json.as_mut_ptr(), json.len(), &mut length) };
    if status == 1 {
        return 0;
    }
    if status != 0 || !unsafe { game_video_decode(json.as_ptr().cast(), length, video) } {
        log_ignored(path.as_ptr());
        return -1;
    }
    0
}
/// # Safety
/// Game and video must be valid initialized objects.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_video_save(game: *const c_void, video: *const GameVideo) -> c_int {
    let Some(video) = (unsafe { video.as_ref() }) else {
        return -1;
    };
    let mut path = [0; 288];
    let mut json = [0; 512];
    if !unsafe { game_storage_video_path(game, path.as_mut_ptr()) } {
        return 0x103;
    }
    if video.overrides == 0 {
        return if unsafe { remove(path.as_ptr()) } == 0
            || errno() == crate::target_abi::posix::ENOENT
        {
            0
        } else {
            -1
        };
    }
    let Some(length) = encode(video, &mut json) else {
        return -1;
    };
    if unsafe { save_file_replace(path.as_ptr(), json.as_ptr(), length) } {
        0
    } else {
        -1
    }
}
