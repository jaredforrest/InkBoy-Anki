use super::{AudioBlock, LIFECYCLE, drain, inkboy_audio_amp, inkboy_audio_cleanup,
    inkboy_audio_delay, inkboy_audio_initialized, inkboy_audio_join, inkboy_audio_lifecycle_give,
    inkboy_audio_lifecycle_take, inkboy_audio_notify, inkboy_audio_release, inkboy_audio_task_ready, locked};

#[unsafe(no_mangle)]
pub extern "C" fn game_audio_shutdown() {
    let Some(_lifecycle) = LIFECYCLE.try_lock() else {
        return;
    };
    if !inkboy_audio_initialized() {
        return;
    }
    locked(|s| {
        s.accepting = false;
        s.enabled = false;
        s.playing = false;
        s.changed();
        // SAFETY: The state lock serializes this amp change with the worker.
        unsafe {
            inkboy_audio_amp(false);
        }
    });
    while locked(|s| s.users) != 0 {
        // SAFETY: Shutdown runs in task context outside the state spinlock.
        unsafe {
            inkboy_audio_delay(1);
        }
    }
    // SAFETY: The lifecycle guard keeps the initialized mutex alive throughout the stop handshake.
    unsafe {
        inkboy_audio_lifecycle_take();
    }
    let notify = locked(|s| {
        s.stop = true;
        inkboy_audio_task_ready()
    });
    if notify {
        // SAFETY: The lifecycle mutex prevents the stopped worker exiting before notification.
        unsafe {
            inkboy_audio_notify();
        }
    }
    // SAFETY: Release the held mutex before waiting on the live completion semaphore.
    unsafe {
        inkboy_audio_lifecycle_give();
        inkboy_audio_join();
    }
    drain(&mut AudioBlock::empty());
    // SAFETY: All submitters have left and the worker has signalled completion.
    unsafe {
        inkboy_audio_release();
        inkboy_audio_cleanup();
    }
    locked(|s| s.stop = false);
}
