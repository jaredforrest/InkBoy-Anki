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
    // These queries only load atomic handles, flags or the build-time crystal frequency.
    safe fn inkboy_audio_initialized() -> bool;
    safe fn inkboy_audio_crystal_hz() -> u32;
    safe fn inkboy_audio_hw_ready() -> bool;
    safe fn inkboy_audio_tx_ready() -> bool;
    safe fn inkboy_audio_amp_ready() -> bool;
    fn inkboy_audio_amp(enabled: bool);
    fn inkboy_audio_release();
    fn inkboy_audio_codec_start(rate: u32) -> bool;
    fn inkboy_audio_output_state(active: bool) -> bool;
    fn inkboy_audio_mute();
    fn inkboy_audio_write(stereo: *const i16, samples: usize) -> bool;
    fn inkboy_audio_create() -> i32;
    fn inkboy_audio_spawn() -> bool;
    fn inkboy_audio_cleanup();
    safe fn inkboy_audio_queue_ready() -> bool;
    safe fn inkboy_audio_task_ready() -> bool;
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
    // SAFETY: The live unlock guard excludes other tasks and these private callbacks never reenter locked.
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

mod worker;
use worker::drain;
pub use worker::inkboy_audio_worker;
mod lifecycle;
mod shutdown;
pub use shutdown::game_audio_shutdown;
pub use lifecycle::{
    game_audio_init, game_audio_output_ready, game_audio_set_enabled, game_audio_set_playing,
    game_audio_submit,
};
mod hardware;
