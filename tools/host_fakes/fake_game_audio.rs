//! Single-threaded fake for one isolated host regression process.
unsafe extern "C" {
    fn host_trace(format: *const std::ffi::c_char, ...);
}
#[unsafe(no_mangle)]
pub static mut fake_audio_enabled_calls: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_audio_playing_on: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_audio_playing_off: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_audio_shutdowns: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_audio_enabled: bool = true;
#[unsafe(no_mangle)]
pub static mut fake_audio_playing: bool = false;
#[unsafe(no_mangle)]
pub static mut fake_audio_volume_db: f32 = 0.0;
#[unsafe(no_mangle)]
pub extern "C" fn game_audio_set_volume(db: f32) {
    // SAFETY: This fixture thread exclusively records requested volume.
    unsafe {
        fake_audio_volume_db = db;
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn game_audio_init(_: u32) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn game_audio_set_enabled(enabled: bool) {
    // SAFETY: Enable calls update the fake output and count synchronously.
    unsafe {
        fake_audio_enabled_calls += 1;
        fake_audio_enabled = enabled;
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn game_audio_set_playing(playing: bool) {
    // SAFETY: Playback state and counters have no audio worker in this host fake.
    unsafe {
        fake_audio_playing = playing;
        if playing {
            fake_audio_playing_on += 1;
        } else {
            fake_audio_playing_off += 1;
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn game_audio_submit(_: *const i16, _: usize) {}
#[unsafe(no_mangle)]
pub extern "C" fn game_audio_shutdown() {
    // SAFETY: The shutdown trace is a literal without arguments and the fixture owns the count.
    unsafe {
        host_trace(c"game_audio_shutdown".as_ptr());
        fake_audio_shutdowns += 1;
    }
}
