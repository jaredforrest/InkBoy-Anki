//! Generation-tagged bounded PCM queue and codec power lifecycle.
use crate::exclusive::Exclusive;
use core::{cell::UnsafeCell, ffi::c_char, slice};
const BLOCK: usize = 524;
#[repr(C)]
struct AudioBlock {
    count: usize,
    nonzero_count: usize,
    generation: u32,
    samples: [i16; BLOCK],
}
crate::target_abi::layout!(AudioBlock, AUDIO_BLOCK_T_SIZE, AUDIO_BLOCK_T_ALIGN,
    count => AUDIO_BLOCK_T_count,
    nonzero_count => AUDIO_BLOCK_T_nonzero_count,
    generation => AUDIO_BLOCK_T_generation,
    samples => AUDIO_BLOCK_T_samples,
);
impl AudioBlock {
    fn empty() -> Self {
        Self {
            count: 0,
            nonzero_count: 0,
            generation: 0,
            samples: [0; BLOCK],
        }
    }
}
#[derive(Default, Clone, Copy)]
struct Counters {
    submitted: u32,
    written: u32,
    dropped: u32,
    submitted_nonzero: u32,
    written_nonzero: u32,
    dropped_nonzero: u32,
}
struct State {
    enabled: bool,
    playing: bool,
    stop: bool,
    accepting: bool,
    users: u32,
    generation: u32,
    available: bool,
    rate: u32,
    counts: Counters,
}
const EMPTY: State = State {
    enabled: false,
    playing: false,
    stop: false,
    accepting: false,
    users: 0,
    generation: 1,
    available: false,
    rate: 0,
    counts: Counters {
        submitted: 0,
        written: 0,
        dropped: 0,
        submitted_nonzero: 0,
        written_nonzero: 0,
        dropped_nonzero: 0,
    },
};
// The codec bridge uses this same SDK spinlock for its amp and task handles.
struct AudioState(UnsafeCell<State>);

// SAFETY: Every reference handed out by locked() is protected by the SDK lock.
unsafe impl Sync for AudioState {}
static STATE: AudioState = AudioState(UnsafeCell::new(EMPTY));
static STEREO: Exclusive<[i16; BLOCK * 2]> = Exclusive::new([0; BLOCK * 2]);
static LIFECYCLE: Exclusive<()> = Exclusive::new(());
unsafe extern "C" {
    fn inkboy_audio_lock();
    fn inkboy_audio_unlock();
    fn inkboy_audio_initialized() -> bool;
    fn inkboy_audio_crystal_hz() -> u32;
    fn inkboy_audio_hw_ready() -> bool;
    fn inkboy_audio_tx_ready() -> bool;
    fn inkboy_audio_amp_ready() -> bool;
    fn inkboy_audio_amp(enabled: bool);
    fn inkboy_audio_release();
    fn inkboy_audio_codec_start(rate: u32) -> bool;
    fn inkboy_audio_output_state(active: bool) -> bool;
    fn inkboy_audio_mute();
    fn inkboy_audio_write(stereo: *const i16, samples: usize) -> bool;
    fn inkboy_audio_create() -> i32;
    fn inkboy_audio_spawn() -> bool;
    fn inkboy_audio_cleanup();
    fn inkboy_audio_queue_ready() -> bool;
    fn inkboy_audio_task_ready() -> bool;
    fn inkboy_audio_receive(block: *mut AudioBlock) -> bool;
    fn inkboy_audio_send(block: *const AudioBlock) -> bool;
    fn inkboy_audio_notify();
    fn inkboy_audio_wait();
    fn inkboy_audio_delay(ticks: u32);
    fn inkboy_audio_ticks() -> u32;
    fn inkboy_audio_lifecycle_take();
    fn inkboy_audio_lifecycle_give();
    fn inkboy_audio_join();
}
macro_rules! log{
    ($level:expr,$format:expr $(,$arg:expr)*)=>{{
        #[cfg(target_arch="xtensa")] #[allow(unused_unsafe)] unsafe{
            unsafe extern "C"{fn esp_log_write(level:i32,tag:*const c_char,format:*const c_char,...);}
            esp_log_write(if $level==b'W'{2}else{3},c"game_audio".as_ptr(),$format.as_ptr() $(,$arg)*);}
        #[cfg(not(target_arch="xtensa"))] #[allow(unused_unsafe)] unsafe{
            unsafe extern "C"{fn host_log(level:c_char,tag:*const c_char,format:*const c_char,...);}
            host_log($level as c_char,c"game_audio".as_ptr(),$format.as_ptr() $(,$arg)*);}
    }}
}
fn locked<R>(f: impl FnOnce(&mut State) -> R) -> R {
    struct Unlock;
    impl Drop for Unlock {
        fn drop(&mut self) {
            // SAFETY: The guard is created after locking and drops once.
            unsafe {
                inkboy_audio_unlock();
            }
        }
    }
    // SAFETY: The platform spinlock excludes all other accesses to STATE.
    unsafe {
        inkboy_audio_lock();
    }
    let _guard = Unlock;
    f(unsafe { &mut *STATE.0.get() })
}
impl State {
    fn active(&self) -> bool {
        self.available && self.enabled && self.playing
    }
    fn dropped(&mut self, block: &AudioBlock) {
        self.counts.dropped = self.counts.dropped.wrapping_add(1);
        self.counts.dropped_nonzero = self
            .counts
            .dropped_nonzero
            .wrapping_add(block.nonzero_count as u32);
    }
    fn written(&mut self, block: &AudioBlock) {
        self.counts.written = self.counts.written.wrapping_add(1);
        self.counts.written_nonzero = self
            .counts
            .written_nonzero
            .wrapping_add(block.nonzero_count as u32);
    }
    fn changed(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }
}
fn drain(block: &mut AudioBlock) {
    while unsafe { inkboy_audio_receive(block) } {
        locked(|s| s.dropped(block));
    }
}
fn stats(last: &mut u32) {
    let now = unsafe { inkboy_audio_ticks() };
    if now.wrapping_sub(*last) < 5000 {
        return;
    }
    let counts = locked(|s| core::mem::take(&mut s.counts));
    if counts.submitted != 0 || counts.written != 0 || counts.dropped != 0 {
        log!(b'I',c"5s blocks submitted/written/dropped=%u/%u/%u nonzero submitted/written/dropped=%u/%u/%u",
            counts.submitted,counts.written,counts.dropped,counts.submitted_nonzero,counts.written_nonzero,counts.dropped_nonzero);
    }
    *last = now;
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_audio_worker() {
    let mut was_active = false;
    let mut handled_generation = 0;
    let mut last = unsafe { inkboy_audio_ticks() };
    let mut block = AudioBlock::empty();
    loop {
        let (mut active, stop, generation, rate) =
            locked(|s| (s.active(), s.stop, s.generation, s.rate));
        if stop {
            unsafe {
                inkboy_audio_lifecycle_take();
                inkboy_audio_lifecycle_give();
            }
            break;
        }
        if active != was_active || generation != handled_generation {
            let mut ok = true;
            if active {
                if !unsafe { inkboy_audio_hw_ready() } && unsafe { inkboy_audio_codec_start(rate) }
                {
                    drain(&mut block);
                }
                ok = unsafe { inkboy_audio_hw_ready() && inkboy_audio_output_state(true) };
            } else if unsafe { inkboy_audio_hw_ready() } {
                locked(|_| unsafe {
                    inkboy_audio_amp(false);
                });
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
            handled_generation = generation;
            was_active = locked(|s| {
                let still = s.active() && !s.stop && s.generation == generation;
                unsafe {
                    inkboy_audio_amp(still);
                }
                still
            });
        }
        if !unsafe { inkboy_audio_queue_ready() } || !unsafe { inkboy_audio_tx_ready() } || !active
        {
            drain(&mut block);
            stats(&mut last);
            unsafe {
                inkboy_audio_wait();
            }
            continue;
        }
        if !unsafe { inkboy_audio_receive(&mut block) } {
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
                s.dropped(&block);
                unsafe {
                    inkboy_audio_amp(false);
                }
            });
            unsafe {
                inkboy_audio_mute();
                inkboy_audio_delay(10);
            }
            was_active = false;
        } else {
            locked(|s| s.written(&block));
        }
        stats(&mut last);
    }
    locked(|_| unsafe {
        inkboy_audio_amp(false);
    });
}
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
fn set_state(enabled: bool, value: bool) {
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
    set_state(true, enabled);
}
#[unsafe(no_mangle)]
pub extern "C" fn game_audio_set_playing(playing: bool) {
    set_state(false, playing);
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
