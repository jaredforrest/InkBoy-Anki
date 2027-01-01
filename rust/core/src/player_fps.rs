//! Rate of changed game images acknowledged by the display.
#[repr(C)]
#[derive(Default)]
pub struct PlayerFps {
    window_start: i64,
    pub frames: u32,
    pub tenths: u32,
}

const _: () = assert!(size_of::<PlayerFps>() == 16);

/// # Safety
/// The caller owns writable storage for one counter, possibly uninitialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn player_fps_reset(counter: *mut PlayerFps, now: i64) {
    // SAFETY: The caller supplies aligned writable storage and write initializes it without reading old bytes.
    unsafe {
        counter.write(PlayerFps {
            window_start: now,
            ..PlayerFps::default()
        })
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn player_fps_presented(counter: &mut PlayerFps) {
    counter.frames = counter.frames.wrapping_add(1);
}

#[unsafe(no_mangle)]
pub extern "C" fn player_fps_poll(counter: &mut PlayerFps, now: i64) -> bool {
    let elapsed = now.saturating_sub(counter.window_start);
    if elapsed < 1_000_000 {
        return false;
    }
    let micros = elapsed as u64;
    let rate = (u64::from(counter.frames) * 10_000_000 + micros / 2) / micros;
    let previous = counter.tenths;
    counter.tenths = rate.min(999) as u32;
    counter.frames = 0;
    counter.window_start = now;
    previous != counter.tenths
}
