use super::{
    AudioBlock, BLOCK, EMPTY, LIFECYCLE, State, c_char, drain, inkboy_audio_amp,
    inkboy_audio_amp_ready, inkboy_audio_cleanup, inkboy_audio_codec_start, inkboy_audio_create,
    inkboy_audio_crystal_hz, inkboy_audio_delay, inkboy_audio_initialized, inkboy_audio_join,
    inkboy_audio_lifecycle_give, inkboy_audio_lifecycle_take, inkboy_audio_notify,
    inkboy_audio_queue_ready, inkboy_audio_release, inkboy_audio_send, inkboy_audio_spawn,
    inkboy_audio_task_ready, locked, slice,
};

#[unsafe(no_mangle)]
pub extern "C" fn game_audio_init(rate: u32) -> i32 {
    let Some(_lifecycle) = LIFECYCLE.try_lock() else {
        return 0x103;
    };
    if unsafe { inkboy_audio_initialized() } {
        return 0x103;
    }
    if !(8000..=48000).contains(&rate) || unsafe { inkboy_audio_crystal_hz() } % (rate * 256) != 0 {
        return 0x102;
    }
    locked(|s| {
        *s = State { rate, ..EMPTY };
    });
    let error = unsafe { inkboy_audio_create() };
    if error != 0 {
        return error;
    }
    let available = unsafe { inkboy_audio_codec_start(rate) };
    locked(|s| s.available = available);
    if available {
        unsafe {
            inkboy_audio_release();
        }
    }
    if !unsafe { inkboy_audio_spawn() } {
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
            unsafe {
                inkboy_audio_amp(false);
            }
        }
        if changed && unsafe { inkboy_audio_task_ready() } {
            s.users += 1;
            true
        } else {
            false
        }
    });
    if notify {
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
    locked(|_| unsafe { inkboy_audio_amp_ready() })
}
/// # Safety
/// mono is null or points to at least count readable i16 samples; memory remains valid until this call returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_audio_submit(mono: *const i16, count: usize) {
    if mono.is_null() || count == 0 || count > BLOCK {
        return;
    }
    let generation = locked(|s| {
        if s.accepting && s.active() && !s.stop && unsafe { inkboy_audio_queue_ready() } {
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
    let samples = unsafe { slice::from_raw_parts(mono, count) };
    block.samples[..count].copy_from_slice(samples);
    block.nonzero_count = samples.iter().filter(|&&sample| sample != 0).count();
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
        s.accepting && unsafe { inkboy_audio_task_ready() }
    });
    if notify {
        unsafe {
            inkboy_audio_notify();
        }
    }
    locked(|s| s.users -= 1);
}
#[unsafe(no_mangle)]
pub extern "C" fn game_audio_shutdown() {
    let Some(_lifecycle) = LIFECYCLE.try_lock() else {
        return;
    };
    if !unsafe { inkboy_audio_initialized() } {
        return;
    }
    locked(|s| {
        s.accepting = false;
        s.enabled = false;
        s.playing = false;
        s.changed();
        unsafe {
            inkboy_audio_amp(false);
        }
    });
    while locked(|s| s.users) != 0 {
        unsafe {
            inkboy_audio_delay(1);
        }
    }
    unsafe {
        inkboy_audio_lifecycle_take();
    }
    let notify = locked(|s| {
        s.stop = true;
        unsafe { inkboy_audio_task_ready() }
    });
    if notify {
        unsafe {
            inkboy_audio_notify();
        }
    }
    unsafe {
        inkboy_audio_lifecycle_give();
        inkboy_audio_join();
    }
    drain(&mut AudioBlock::empty());
    unsafe {
        inkboy_audio_release();
        inkboy_audio_cleanup();
    }
    locked(|s| s.stop = false);
}
