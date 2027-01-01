use super::{
    GameVideo, c_char, c_int, c_void, encode, errno, game_storage_video_path, game_video_decode,
    remove, rom_file_read_upto, save_file_replace,
};

unsafe fn log_ignored(path: *const c_char) {
    #[cfg(target_arch = "xtensa")]
    // SAFETY: The tag and format are static and path supplies the single terminated string argument.
    unsafe {
        unsafe extern "C" {
            fn esp_log_write(level: c_int, tag: *const c_char, format: *const c_char, ...);
        }
        esp_log_write(2, c"video".as_ptr(), c"ignoring %s\n".as_ptr(), path);
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: The caller holds a terminated path through this synchronous host log call.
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
    // SAFETY: The caller grants exclusive access to the non-null video output.
    unsafe {
        video.write(GameVideo::default());
    }
    let mut path = [0; 288];
    let mut json = [0; 512];
    let mut length = 0;
    // SAFETY: The game entry remains readable and path provides the required 288 writable bytes.
    if !unsafe { game_storage_video_path(game, path.as_mut_ptr()) } {
        return 0x103;
    }
    let status =
        // SAFETY: The path was terminated on success and json and length are independent writable outputs.
        unsafe { rom_file_read_upto(path.as_ptr(), json.as_mut_ptr(), json.len(), &mut length) };
    if status == 1 {
        return 0;
    }
    // SAFETY: A successful bounded read supplied length bytes separate from the writable video slot.
    if status != 0 || length > json.len() || !unsafe { game_video_decode(json.as_ptr().cast(), length, video) } {
        // SAFETY: The successful path builder terminated this local filename.
        unsafe { log_ignored(path.as_ptr()) };
        return -1;
    }
    0
}
/// # Safety
/// Game and video must be valid initialized objects.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_video_save(game: *const c_void, video: *const GameVideo) -> c_int {
    // SAFETY: The caller supplies an initialized video record and null is rejected.
    let Some(video) = (unsafe { video.as_ref() }) else {
        return -1;
    };
    let mut path = [0; 288];
    let mut json = [0; 512];
    // SAFETY: The selected entry is live and the local path covers the full 288-byte contract.
    if !unsafe { game_storage_video_path(game, path.as_mut_ptr()) } {
        return 0x103;
    }
    if video.overrides == 0 {
        // SAFETY: The path builder returned a terminated name and its storage remains live.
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
    // SAFETY: The local path is terminated and encode returned the initialized payload length.
    if unsafe { save_file_replace(path.as_ptr(), json.as_ptr(), length) } {
        0
    } else {
        -1
    }
}
