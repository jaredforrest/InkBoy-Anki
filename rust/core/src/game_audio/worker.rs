use super::{
    AudioBlock, STEREO, c_char, inkboy_audio_amp, inkboy_audio_codec_start, inkboy_audio_delay,
    inkboy_audio_hw_ready, inkboy_audio_lifecycle_give, inkboy_audio_lifecycle_take,
    inkboy_audio_mute, inkboy_audio_output_state, inkboy_audio_queue_ready, inkboy_audio_receive,
    inkboy_audio_release, inkboy_audio_ticks, inkboy_audio_tx_ready, inkboy_audio_wait,
    inkboy_audio_write, locked,
};

pub(super) fn drain(block: &mut AudioBlock) {
    // SAFETY: The worker or post-join drain owns this writable block until the queue copy returns.
    while unsafe { inkboy_audio_receive(block) } {
        locked(|s| s.dropped(block));
    }
}
fn stats(last: &mut u32) {
    // SAFETY: Statistics run in audio task context with the scheduler active.
    let now = unsafe { inkboy_audio_ticks() };
    if now.wrapping_sub(*last) < 5000 {
        return;
    }
    let counts = locked(|s| core::mem::take(&mut s.counts));
    if counts.submitted != 0 || counts.written != 0 || counts.dropped != 0 {
        log!(b'I',c"5s blocks submitted/written/dropped=%u/%u/%u nonzero submitted/written/dropped=%u/%u/%u",
            counts.submitted, counts.written, counts.dropped, counts.submitted_nonzero, counts.written_nonzero,
            counts.dropped_nonzero);
    }
    *last = now;
}
fn transition(mut active: bool, rate: u32, block: &mut AudioBlock) -> bool {
    let mut ok = true;
    if active {
        // SAFETY: The sole worker starts the codec with the rate validated at initialization.
        if !inkboy_audio_hw_ready() && unsafe { inkboy_audio_codec_start(rate) } {
            drain(block);
        }
        // SAFETY: The worker owns the ready codec and shutdown waits for it to exit.
        ok = unsafe { inkboy_audio_hw_ready() && inkboy_audio_output_state(true) };
    } else if inkboy_audio_hw_ready() {
        // SAFETY: The state lock serializes amp changes before powering down.
        locked(|_| unsafe {
            inkboy_audio_amp(false);
        });
        // SAFETY: Only the worker can release the ready hardware until shutdown joins it.
        unsafe {
            inkboy_audio_release();
        }
    }
    if !ok {
        let failed = locked(|s| {
            if s.available {
                s.enabled = false;
                s.changed();
                active = false;
                true
            } else {
                false
            }
        });
        if failed {
            log!(b'W', c"Audio state transition failed; disabling output");
        }
    }
    active
}

fn write_block(block: &AudioBlock) -> bool {
    let written = if let Some(mut stereo) = STEREO.try_lock() {
        for (pair, sample) in stereo
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(&block.samples[..block.count])
        {
            pair.fill(*sample);
        }
        // SAFETY: The platform writes the initialized interleaved samples synchronously.
        unsafe { inkboy_audio_write(stereo.as_ptr(), block.count) }
    } else {
        false
    };
    if !written {
        log!(b'W', c"I2S write failed; dropping audio block");
        locked(|s| {
            s.dropped(block);
            // SAFETY: This failed write still belongs to the worker and the state lock protects the amp.
            unsafe {
                inkboy_audio_amp(false);
            }
        });
        // SAFETY: The codec remains owned by the worker. Delay runs after releasing the spinlock.
        unsafe {
            inkboy_audio_mute();
            inkboy_audio_delay(10);
        }
        return false;
    } else {
        locked(|s| s.written(block));
    }
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn inkboy_audio_worker() {
    let mut was_active = false;
    let mut handled_generation = 0;
    // SAFETY: The RTOS starts the worker with a running tick counter.
    let mut last = unsafe { inkboy_audio_ticks() };
    let mut block = AudioBlock::empty();
    loop {
        let (mut active, stop, generation, rate) = locked(|s| (s.active(), s.stop, s.generation, s.rate));
        if stop {
            // SAFETY: Shutdown keeps the lifecycle mutex alive until this worker acknowledges stop.
            unsafe {
                inkboy_audio_lifecycle_take();
                inkboy_audio_lifecycle_give();
            }
            break;
        }
        if active != was_active || generation != handled_generation {
            active = transition(active, rate, &mut block);
            handled_generation = generation;
            was_active = locked(|s| {
                let still = s.active() && !s.stop && s.generation == generation;
                // SAFETY: The state lock holds the rechecked generation stable across the amp update.
                unsafe {
                    inkboy_audio_amp(still);
                }
                still
            });
        }
        if !inkboy_audio_queue_ready() || !inkboy_audio_tx_ready() || !active {
            drain(&mut block);
            stats(&mut last);
            // SAFETY: The current task waits outside the spinlock and shutdown notifies it before joining.
            unsafe {
                inkboy_audio_wait();
            }
            continue;
        }
        // SAFETY: The worker owns a full writable AudioBlock and shutdown retains the queue until join.
        if !unsafe { inkboy_audio_receive(&mut block) } {
            // SAFETY: Only the worker consumes its task notifications, with no state lock held.
            unsafe {
                inkboy_audio_wait();
            }
            continue;
        }
        let current = locked(|s| s.active() && block.generation == s.generation && !s.stop);
        if !current {
            locked(|s| s.dropped(&block));
            continue;
        }
        if !write_block(&block) {
            was_active = false;
        }
        stats(&mut last);
    }
    // SAFETY: The worker still owns hardware and holds the state lock for the final amp change.
    locked(|_| unsafe {
        inkboy_audio_amp(false);
    });
}
