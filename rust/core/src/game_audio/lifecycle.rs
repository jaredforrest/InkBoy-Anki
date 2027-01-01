use super::{
    AudioBlock, BLOCK, EMPTY, LIFECYCLE, State, c_char, inkboy_audio_amp,
    inkboy_audio_amp_ready, inkboy_audio_cleanup, inkboy_audio_codec_start, inkboy_audio_create,
    inkboy_audio_crystal_hz, inkboy_audio_initialized,
    inkboy_audio_notify,
    inkboy_audio_queue_ready, inkboy_audio_release, inkboy_audio_send, inkboy_audio_spawn,
    inkboy_audio_task_ready, locked, slice,
};

#[unsafe(no_mangle)]
pub extern "C" fn game_audio_init(rate: u32) -> i32 {
    let Some(_lifecycle) = LIFECYCLE.try_lock() else {
        return 0x103;
    };
    if inkboy_audio_initialized() {
        return 0x103;
    }
    if !(8000..=48000).contains(&rate) || inkboy_audio_crystal_hz() % (rate * 256) != 0 {
        return 0x102;
    }
    locked(|s| {
        *s = State { rate, ..EMPTY };
    });
    // SAFETY: The lifecycle guard excludes competing initialization and the queue is absent.
    let error = unsafe { inkboy_audio_create() };
    if error != 0 {
        return error;
    }
    // SAFETY: No worker has started and the clock divisor was checked before creating hardware.
    let available = unsafe { inkboy_audio_codec_start(rate) };
    locked(|s| s.available = available);
    if available {
        // SAFETY: The initializing task still owns the successfully probed codec.
        unsafe {
            inkboy_audio_release();
        }
    }
    // SAFETY: The queue and both synchronization handles are initialized before the worker starts.
    if !unsafe { inkboy_audio_spawn() } {
        // SAFETY: Failed spawn transferred no ownership. Release handles under the lifecycle guard.
        unsafe {
            inkboy_audio_release();
            inkboy_audio_cleanup();
        }
        return 0x101;
    }
    locked(|s| s.accepting = true);
    log!(
        b'I',
        c"Output %u Hz, hardware %s",
        rate,
        if available {
            c"ready, powered down until playback".as_ptr()
        } else {
            c"silent".as_ptr()
        }
    );
    0
}
enum AudioState {
    Enabled,
    Playing,
}

fn set_state(state: AudioState, value: bool) {
    let enabled = matches!(state, AudioState::Enabled);
    let notify = locked(|s| {
        if !s.accepting {
            return false;
        }
        let previous = if enabled { s.enabled } else { s.playing };
        let changed = previous != value;
        if changed {
            s.changed();
        }
        if enabled {
            s.enabled = value;
        } else {
            s.playing = value;
        }
        if !value {
            // SAFETY: The state lock serializes amp changes while accepting prevents teardown.
            unsafe {
                inkboy_audio_amp(false);
            }
        }
        if changed && inkboy_audio_task_ready() {
            s.users += 1;
            true
        } else {
            false
        }
    });
    if notify {
        // SAFETY: The users count pins the worker handle through notification.
        unsafe {
            inkboy_audio_notify();
        }
        locked(|s| s.users -= 1);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn game_audio_set_enabled(enabled: bool) {
    set_state(AudioState::Enabled, enabled);
}
#[unsafe(no_mangle)]
pub extern "C" fn game_audio_set_playing(playing: bool) {
    set_state(AudioState::Playing, playing);
}
#[unsafe(no_mangle)]
pub extern "C" fn game_audio_output_ready() -> bool {
    locked(|_| inkboy_audio_amp_ready())
}
/// # Safety
/// mono is null or points to at least count readable i16 samples; memory remains valid until this call returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_audio_submit(mono: *const i16, count: usize) {
    if mono.is_null() || count == 0 || count > BLOCK {
        return;
    }
    let generation = locked(|s| {
        if s.accepting && s.active() && !s.stop && inkboy_audio_queue_ready() {
            s.users += 1;
            Some(s.generation)
        } else {
            None
        }
    });
    let Some(generation) = generation else {
        return;
    };
    let mut block = AudioBlock::empty();
    block.count = count;
    block.generation = generation;
    // SAFETY: The caller supplies aligned readable samples and count is bounded by BLOCK.
    let samples = unsafe { slice::from_raw_parts(mono, count) };
    block.samples[..count].copy_from_slice(samples);
    block.nonzero_count = samples.iter().filter(|&&sample| sample != 0).count();
    // SAFETY: The user reservation keeps the queue live while it copies one complete AudioBlock.
    let queued = unsafe { inkboy_audio_send(&block) };
    let notify = locked(|s| {
        s.counts.submitted = s.counts.submitted.wrapping_add(1);
        s.counts.submitted_nonzero = s
            .counts
            .submitted_nonzero
            .wrapping_add(block.nonzero_count as u32);
        if !queued {
            s.dropped(&block);
        }
        s.accepting && inkboy_audio_task_ready()
    });
    if notify {
        // SAFETY: Shutdown waits for this submission to release its user reservation.
        unsafe {
            inkboy_audio_notify();
        }
    }
    locked(|s| s.users -= 1);
}
