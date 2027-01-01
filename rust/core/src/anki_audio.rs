//! Local mono PCM playback at the shared DAC's existing sampling rate.
use crate::device_status::esp_timer_get_time;
use crate::media::inkboy_media_name_with_source;
use core::{
    ffi::{CStr, c_char, c_void},
    ptr::NonNull,
};

const ROOT: &[u8] = b"/sdcard/inkboy/audio/";
const SAMPLE_RATE: usize = 31250;
const BLOCK: usize = 524;
const STARTUP_US: i64 = 250_000;
const DRAIN_US: i64 = 150_000;

unsafe extern "C" {
    fn inkboy_storage_file_info(path: *const c_char, size: *mut usize) -> i32;
    fn settings_ui_sound_enabled() -> bool;
    fn game_audio_set_playing(playing: bool);
    fn game_audio_submit(samples: *const i16, count: usize);
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fclose(file: *mut c_void) -> i32;
    fn fread(data: *mut c_void, size: usize, count: usize, file: *mut c_void) -> usize;
}

struct PcmFile(NonNull<c_void>);

impl PcmFile {
    fn open(path: &CStr) -> Option<Self> {
        // SAFETY: Both arguments are NUL-terminated and live through fopen.
        NonNull::new(unsafe { fopen(path.as_ptr(), c"rb".as_ptr()) }).map(Self)
    }

    fn read(&mut self, samples: &mut [i16; BLOCK]) -> usize {
        // SAFETY: The file is open and the sample array has BLOCK writable elements.
        unsafe { fread(samples.as_mut_ptr().cast(), 2, BLOCK, self.0.as_ptr()) }
    }
}

impl Drop for PcmFile {
    fn drop(&mut self) {
        // SAFETY: This object exclusively owns the open file.
        unsafe {
            fclose(self.0.as_ptr());
        }
    }
}

enum Playback {
    Idle,
    Playing { file: PcmFile, next: i64 },
    Draining { next: i64 },
}

pub(crate) struct Audio(Playback);

fn audio_path(fields: &CStr, ordinal: u32, source: u32) -> Option<[u8; 42]> {
    let mut path = [0; 42];
    path[..ROOT.len()].copy_from_slice(ROOT);
    let name = &mut path[ROOT.len()..];
    // SAFETY: fields is a valid string and the suffix buffer has name.len() bytes.
    if !unsafe {
        inkboy_media_name_with_source(
            fields.as_ptr(),
            ordinal,
            source,
            name.as_mut_ptr().cast(),
            name.len(),
        )
    } {
        return None;
    }
    let mut size = 0;
    // SAFETY: The media routine NUL-terminates its output; size is writable.
    if unsafe { inkboy_storage_file_info(path.as_ptr().cast(), &mut size) } != 0
        || size == 0
        || size % 2 != 0
        || size > 60 * SAMPLE_RATE * 2
    {
        return None;
    }
    Some(path)
}

impl Audio {
    pub(crate) fn new() -> Self {
        Self(Playback::Idle)
    }

    pub(crate) fn available(fields: &CStr, ordinal: u32, source: u32) -> bool {
        // SAFETY: the setting reads an atomic toggle by value before checking the SD path.
        (unsafe { settings_ui_sound_enabled() }) && audio_path(fields, ordinal, source).is_some()
    }

    pub(crate) fn stop(&mut self) {
        let active = !matches!(self.0, Playback::Idle);
        self.0 = Playback::Idle;
        if active {
            // SAFETY: the playback file has been released and the shared audio service serializes its state change.
            unsafe {
                game_audio_set_playing(false);
            }
        }
    }

    pub(crate) fn play(&mut self, fields: &CStr, ordinal: u32, source: u32) {
        self.stop();
        // SAFETY: playback rechecks the atomic sound preference after stopping the previous file.
        if !unsafe { settings_ui_sound_enabled() } {
            return;
        }
        let Some(path) = audio_path(fields, ordinal, source) else {
            return;
        };
        let Ok(path) = CStr::from_bytes_until_nul(&path) else {
            return;
        };
        let Some(file) = PcmFile::open(path) else {
            return;
        };
        // SAFETY: the reviewer owns the opened PCM stream and playback changes under the DAC service lock.
        unsafe {
            game_audio_set_playing(true);
        }
        self.0 = Playback::Playing {
            file,
            next: esp_timer_get_time() + STARTUP_US,
        };
    }

    pub(crate) fn deadline(&self, fallback: i64) -> i64 {
        match &self.0 {
            Playback::Idle => fallback,
            Playback::Playing { next, .. } | Playback::Draining { next } => (*next).min(fallback),
        }
    }

    pub(crate) fn poll(&mut self) {
        let now = esp_timer_get_time();
        match &mut self.0 {
            Playback::Playing { file, next } if now >= *next => {
                let mut samples = [0i16; BLOCK];
                let count = file.read(&mut samples);
                if count != 0 {
                    // SAFETY: samples contains count initialized PCM values.
                    unsafe {
                        game_audio_submit(samples.as_ptr(), count);
                    }
                }
                if count < BLOCK {
                    self.0 = Playback::Draining {
                        next: now + DRAIN_US,
                    };
                } else {
                    *next = (*next + count as i64 * 1_000_000 / SAMPLE_RATE as i64).max(now);
                }
            }
            Playback::Draining { next } if now >= *next => self.stop(),
            _ => (),
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.stop();
    }
}
