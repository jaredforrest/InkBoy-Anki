//! The application task changes cartridge metadata only after draining the
//! writer and pausing the emulator. The writer owns its buffer until drained.
#[cfg(not(target_arch = "xtensa"))]
use crate::display_config::Recovery;
use crate::{
    display_config::{
        DisplayConfig, GameVideo, display_config_get, display_config_recovery,
        display_config_set_game_video, display_config_set_playing,
    },
    exclusive::Critical,
    frame::{
        LatestFrame, PACKED_BYTES, latest_frame_acquire, latest_frame_publish, latest_frame_seed,
        orientation_rotate_packed, orientation_rotated,
    },
    game_selection::GameEntry,
};
use core::{
    ffi::{c_char, c_void},
    ptr,
    sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::SeqCst},
};
#[cfg(target_arch = "xtensa")]
use ffi::esp_ptr_external_ram;
#[cfg(feature = "physical-test")]
use ffi::screen_close;
#[cfg(target_arch = "xtensa")]
use tasks::vTaskDelete;
type Handle = *mut c_void;
const PSRAM: u32 = (1 << 10) | (1 << 2);
const IMAGE_PERIOD: i64 = 33334;
const INTERNAL: u32 = 1 << 11;
static PAUSED: AtomicBool = AtomicBool::new(true);
static PUBLISH: AtomicBool = AtomicBool::new(false);
static EMULATED: AtomicU32 = AtomicU32::new(0);
static DEADLINE: Critical<i64> = Critical::new(0);
// SAFETY: LatestFrame contains only byte arrays and unsigned integers, seeded before publication.
static mut COMPLETED: LatestFrame = unsafe { core::mem::zeroed() };
// SAFETY: GameEntry contains only a byte array, zero representing an empty terminated name.
static mut CURRENT: GameEntry = unsafe { core::mem::zeroed() };
static mut ROM: *mut u8 = ptr::null_mut();
static mut SIZE: usize = 0;
static mut CRC: u32 = 0;
static READY: AtomicBool = AtomicBool::new(false);
static DIRTY: AtomicBool = AtomicBool::new(false);
// Keep the 16 KiB menu catalog outside scarce internal RAM.
#[cfg_attr(target_arch = "xtensa", unsafe(link_section = ".ext_ram.bss"))]
// SAFETY: All 64 entries have the same all-zero empty name representation as CURRENT.
static mut GAMES: [GameEntry; 64] = unsafe { core::mem::zeroed() };
static CORE: Mutex = Mutex::empty();
static TASK_LOCK: Mutex = Mutex::empty();
static mut TASK: Handle = ptr::null_mut();
macro_rules! log {
    ($severity:expr, $format:expr $(, $arg:expr)* $(,)?) => {{
        #[allow(unused_unsafe)]
        unsafe {
            #[cfg(target_arch = "xtensa")]
            {
                unsafe extern "C" {
                    fn esp_log_write(level: i32, tag: *const c_char, format: *const c_char, ...);
                }
                let level = match $severity { b'E' => 1, b'W' => 2, _ => 3 };
                esp_log_write(level, c"player".as_ptr(), $format.as_ptr() $(, $arg)*);
            }
            #[cfg(not(target_arch = "xtensa"))]
            {
                unsafe extern "C" {
                    fn host_log(level: c_char, tag: *const c_char, format: *const c_char, ...);
                }
                host_log($severity as c_char, c"player".as_ptr(), $format.as_ptr() $(, $arg)*);
            }
        }
    }};
}

mod ffi;
use ffi::{
    esp_timer_get_time, game_audio_set_playing, game_audio_submit, game_storage_crc32,
    game_storage_has_checkpoint, game_storage_has_state, game_storage_load_state,
    game_storage_read_checkpoint, game_storage_save, game_storage_save_state,
    game_storage_write_checkpoint, game_video_load, game_video_save, gb_emulator_audio_samples,
    gb_emulator_buttons, gb_emulator_diagnostics, gb_emulator_error, gb_emulator_frame,
    gb_emulator_init, gb_emulator_pixels, gb_emulator_save_clean, gb_emulator_save_copy,
    gb_emulator_save_dirty, gb_emulator_save_load, gb_emulator_save_size, gb_emulator_shutdown,
    gb_emulator_state_copy, gb_emulator_state_load, gb_emulator_state_size, gb_video_convert_fast,
    gb_video_prepare_gray, gray_settings_ui_load, heap_caps_free, heap_caps_get_free_size,
    heap_caps_get_largest_free_block, heap_caps_malloc, input_buttons, input_connected,
    input_hardware_event, input_report_count, input_set_gameplay, menu_notice, screen_fail,
    screen_failed, screen_full_refresh, screen_packed_image, screen_panel,
    screen_partial_activations, screen_take_display, screen_video, ssd1681_create, ssd1681_destroy,
    ssd1681_enable_continuous_play, ssd1681_power_on,
};
mod tasks;
use tasks::{
    Mutex, notify, uxTaskPriorityGet, vTaskDelay, vTaskPrioritySet, wait, xTaskCreatePinnedToCore,
    xTaskGetCurrentTaskHandle,
};
#[cfg(feature = "physical-test")]
mod benchmark;
mod checkpoints;
mod display;
mod emulator;
#[cfg(not(target_arch = "xtensa"))]
pub mod fixtures;
mod saves;
mod selection;
mod video;
pub use checkpoints::{game_session_slot_exists, inkboy_game_mark_dirty, inkboy_game_state_dirty};
pub use display::game_session_play;
pub use selection::{
    game_session_resume_after_anki, game_session_select, game_session_suspend_for_anki,
};

#[unsafe(no_mangle)]
pub extern "C" fn game_session_ready() -> bool {
    READY.load(SeqCst)
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_name() -> *const c_char {
    (&raw const CURRENT).cast()
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_wake() {
    if TASK_LOCK.ready() {
        // SAFETY: TASK_LOCK excludes worker retirement until the notification is dispatched.
        TASK_LOCK.with(|| unsafe {
            if !TASK.is_null() {
                notify(TASK)
            }
        })
    }
}

fn pause(value: bool) {
    PAUSED.store(value, SeqCst);
    game_session_wake();
}
fn pause_core() {
    DEADLINE.with(|d| *d = 0);
    pause(true);
    // SAFETY: Pausing on the application task stops playback before retiring published frames.
    unsafe { game_audio_set_playing(false) };
    CORE.with(|| PUBLISH.store(false, SeqCst));
}

fn start_completed_frames() {
    // SAFETY: CORE excludes frame production while seeding from the active emulator pixels.
    CORE.with(|| unsafe {
        latest_frame_seed(&raw mut COMPLETED, gb_emulator_pixels());
        PUBLISH.store(true, SeqCst);
    });
}

fn snapshot() {
    // SAFETY: The display task owns the packed destination, disjoint from the acquired or locked frame.
    unsafe {
        let packed = screen_packed_image();
        let copy = |frame| {
            if orientation_rotated() {
                orientation_rotate_packed(packed, frame)
            } else {
                ptr::copy_nonoverlapping(frame, packed, PACKED_BYTES)
            }
        };
        if PUBLISH.load(SeqCst) && !PAUSED.load(SeqCst) {
            copy(latest_frame_acquire(&raw mut COMPLETED));
        } else {
            CORE.with(|| copy(gb_emulator_pixels()));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn game_session_start() -> bool {
    if TASK_LOCK.init()
        && CORE.init()
        && saves::start()
        // SAFETY: Startup supplies a static name and dedicated handle slot before enabling session play.
        && unsafe {
            xTaskCreatePinnedToCore(
                emulator::run,
                c"gb_player".as_ptr(),
                8192,
                ptr::null_mut(),
                4,
                &raw mut TASK,
                1,
            )
        } == 1
    {
        return true;
    }
    log!(
        b'E',
        c"PLAYER_START_FAILED,internal_free,%u,internal_largest,%u",
        heap_caps_get_free_size(INTERNAL),
        heap_caps_get_largest_free_block(INTERNAL)
    );
    false
}
