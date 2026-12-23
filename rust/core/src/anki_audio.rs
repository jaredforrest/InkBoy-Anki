//! Local mono PCM playback at the shared DAC's existing sampling rate.
use crate::media::inkboy_media_name_with_source;
use core::{
    ffi::{c_char, c_void},
    ptr,
};
const ROOT: &[u8] = b"/sdcard/inkboy/audio/";
const SAMPLE_RATE: usize = 31250;
const BLOCK: usize = 524;
const STARTUP_US: i64 = 250_000;
const DRAIN_US: i64 = 150_000;
#[repr(C)]
pub struct Audio {
    pub file: *mut c_void,
    pub next: i64,
    pub draining: bool,
}
unsafe extern "C" {
    fn inkboy_storage_file_info(path: *const c_char, size: *mut usize) -> i32;
    fn settings_ui_sound_enabled() -> bool;
    fn game_audio_set_playing(playing: bool);
    fn game_audio_submit(samples: *const i16, count: usize);
    fn esp_timer_get_time() -> i64;
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fclose(file: *mut c_void) -> i32;
    fn fread(data: *mut c_void, size: usize, count: usize, file: *mut c_void) -> usize;
}
fn audio_path(fields: *const c_char, ordinal: u32, source: u32) -> Option<[u8; 42]> {
    let mut path = [0; 42];
    path[..ROOT.len()].copy_from_slice(ROOT);
    if !unsafe {
        inkboy_media_name_with_source(
            fields,
            ordinal,
            source,
            path[ROOT.len()..].as_mut_ptr().cast(),
            21,
        )
    } {
        return None;
    }
    let mut size = 0;
    if unsafe { inkboy_storage_file_info(path.as_ptr().cast(), &mut size) } != 0
        || size == 0
        || size % 2 != 0
        || size > 60 * SAMPLE_RATE * 2
    {
        return None;
    }
    Some(path)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_audio_available(
    fields: *const c_char,
    ordinal: u32,
    source: u32,
) -> bool {
    (unsafe { settings_ui_sound_enabled() }) && audio_path(fields, ordinal, source).is_some()
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_audio_stop(audio: *mut Audio) {
    let audio = unsafe { &mut *audio };
    let active = !audio.file.is_null() || audio.draining;
    if !audio.file.is_null() {
        unsafe {
            fclose(audio.file);
        }
    }
    *audio = Audio {
        file: ptr::null_mut(),
        next: 0,
        draining: false,
    };
    if active {
        unsafe {
            game_audio_set_playing(false);
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_audio_play(
    audio: *mut Audio,
    fields: *const c_char,
    ordinal: u32,
    source: u32,
) {
    unsafe {
        anki_audio_stop(audio);
    }
    if !unsafe { settings_ui_sound_enabled() } {
        return;
    }
    let Some(path) = audio_path(fields, ordinal, source) else {
        return;
    };
    let audio = unsafe { &mut *audio };
    audio.file = unsafe { fopen(path.as_ptr().cast(), c"rb".as_ptr()) };
    if audio.file.is_null() {
        return;
    }
    unsafe {
        game_audio_set_playing(true);
    }
    audio.next = unsafe { esp_timer_get_time() } + STARTUP_US;
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_audio_deadline(audio: *const Audio, fallback: i64) -> i64 {
    let audio = unsafe { &*audio };
    if !audio.file.is_null() || audio.draining {
        audio.next.min(fallback)
    } else {
        fallback
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_audio_poll(audio: *mut Audio) {
    let audio = unsafe { &mut *audio };
    let now = unsafe { esp_timer_get_time() };
    if (audio.file.is_null() && !audio.draining) || now < audio.next {
        return;
    }
    if audio.draining {
        unsafe {
            anki_audio_stop(audio);
        }
        return;
    }
    let mut samples = [0i16; BLOCK];
    let count = unsafe { fread(samples.as_mut_ptr().cast(), 2, BLOCK, audio.file) };
    if count != 0 {
        unsafe {
            game_audio_submit(samples.as_ptr(), count);
        }
    }
    if count < BLOCK {
        unsafe {
            fclose(audio.file);
        }
        audio.file = ptr::null_mut();
        audio.draining = true;
        audio.next = now + DRAIN_US;
    } else {
        audio.next = (audio.next + (count as i64) * 1_000_000 / SAMPLE_RATE as i64).max(now);
    }
}
