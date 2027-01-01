#[cfg(target_arch = "xtensa")]
use super::PACKED_BYTES;
use super::{GameEntry, GameVideo, Handle, c_char, c_void};
pub(crate) use crate::device_status::{esp_timer_get_time, screen_failed};
use crate::game_transfer::RomIdentity;
#[repr(C)]
pub(super) struct Diagnostics {
    pub error: i32,
    pub argument: u16,
    pub pc: u16,
    pub reads: u32,
    pub writes: u32,
    pub address: u16,
    pub first_pc: u16,
}
unsafe extern "C" {
    pub fn heap_caps_malloc(size: usize, caps: u32) -> Handle;
    pub fn heap_caps_free(data: Handle);
    pub fn heap_caps_get_free_size(caps: u32) -> usize;
    pub fn heap_caps_get_largest_free_block(caps: u32) -> usize;
    #[cfg(target_arch = "xtensa")]
    pub fn esp_ptr_external_ram(data: *const c_void) -> bool;
    pub fn game_storage_save(entry: *const GameEntry, data: *const u8, size: usize) -> i32;
    pub fn game_storage_crc32(data: *const c_void, size: usize) -> u32;
    pub fn game_storage_write_checkpoint(
        entry: *const GameEntry,
        slot: u32,
        identity: RomIdentity,
        data: *const u8,
        size: usize,
    ) -> i32;
    pub fn game_storage_read_checkpoint(
        entry: *const GameEntry,
        slot: u32,
        identity: RomIdentity,
        data: *mut u8,
        size: usize,
    ) -> i32;
    pub fn game_storage_has_checkpoint(
        entry: *const GameEntry,
        slot: u32,
        identity: RomIdentity,
        size: usize,
        exists: *mut bool,
    ) -> i32;
    pub fn game_storage_save_state(
        entry: *const GameEntry,
        crc: u32,
        rom: u32,
        data: *const u8,
        size: usize,
    ) -> i32;
    pub fn game_storage_load_state(
        entry: *const GameEntry,
        crc: u32,
        rom: u32,
        data: *mut u8,
        size: usize,
    ) -> i32;
    pub fn game_storage_has_state(
        entry: *const GameEntry,
        crc: u32,
        rom: u32,
        size: usize,
        exists: *mut bool,
    ) -> i32;
    pub fn game_video_load(entry: *const c_void, video: *mut GameVideo) -> i32;
    pub fn game_video_save(entry: *const c_void, video: *const GameVideo) -> i32;
    pub fn game_audio_set_playing(active: bool);
    pub fn game_audio_submit(mono: *const i16, count: usize);
    pub fn gb_emulator_init(rom: *const u8, size: usize) -> bool;
    pub fn gb_emulator_shutdown();
    pub fn gb_emulator_frame(skip: bool) -> bool;
    pub fn gb_emulator_pixels() -> *const u8;
    pub fn gb_emulator_save_size() -> usize;
    pub fn gb_emulator_save_copy(data: *mut u8, size: usize) -> bool;
    pub fn gb_emulator_save_load(data: *const u8, size: usize) -> bool;
    pub fn gb_emulator_save_dirty() -> bool;
    pub fn gb_emulator_save_clean();
    pub fn gb_emulator_state_size() -> usize;
    pub fn gb_emulator_state_copy(data: *mut u8, size: usize) -> bool;
    pub fn gb_emulator_state_load(data: *const u8, size: usize) -> bool;
    pub fn gb_emulator_buttons(buttons: u8);
    pub fn gb_emulator_error() -> i32;
    pub fn gb_emulator_audio_samples(data: *mut i16, size: usize) -> usize;
    pub fn gb_emulator_diagnostics() -> Diagnostics;
    pub fn gb_video_prepare_gray(video: *mut u8, image: *const u8, panel: *mut u8) -> u32;
    pub fn gb_video_convert_fast(video: *mut u8, image: *const u8, panel: *mut u8) -> u32;
    pub fn menu_notice(title: *const c_char, subtitle: *const c_char, message: *const c_char);
    pub fn input_buttons() -> u8;
    pub fn input_report_count() -> u32;
    pub fn input_connected() -> bool;
    pub fn input_set_gameplay(active: bool);
    pub fn input_hardware_event() -> u32;
    pub fn screen_panel() -> *mut u8;
    pub fn screen_packed_image() -> *mut u8;
    pub fn screen_video() -> *mut u8;
    pub fn screen_fail();
    #[cfg(feature = "physical-test")]
    pub fn screen_close() -> bool;
    pub fn screen_full_refresh(display: Handle) -> i32;
    pub fn screen_partial_activations() -> u32;
    pub fn screen_take_display(display: Handle, activations: u32, analog: bool) -> bool;
    pub fn ssd1681_create(config: *const c_void, display: *mut Handle) -> i32;
    pub fn ssd1681_power_on(display: Handle) -> i32;
    pub fn ssd1681_enable_continuous_play(display: Handle) -> i32;
    pub fn ssd1681_destroy(display: Handle) -> i32;
    pub fn gray_settings_ui_load();
}

crate::target_abi::layout!(Diagnostics, GB_DIAG_SIZE, GB_DIAG_ALIGN,
 error => GB_DIAG_error,
 argument => GB_DIAG_error_argument,
 pc => GB_DIAG_error_pc,
 reads => GB_DIAG_ignored_io_reads,
 writes => GB_DIAG_ignored_io_writes,
 address => GB_DIAG_first_ignored_io_address,
 first_pc => GB_DIAG_first_ignored_io_pc,
);
#[cfg(target_arch = "xtensa")]
const _: () = {
    use crate::target_abi::sdk::{
        GAME_CATALOG_MAX, GB_AUDIO_FRAME_SAMPLES_MAX, GB_PACKED_BYTES, GB_VIDEO_SIZE,
        GRAY_PROFILE_T_holds_hi, GRAY_PROFILE_T_holds_lo,
    };
    assert!(GB_AUDIO_FRAME_SAMPLES_MAX == 524 && GAME_CATALOG_MAX == 64);
    assert!(GB_PACKED_BYTES == PACKED_BYTES && GB_VIDEO_SIZE == PACKED_BYTES + 1);
    assert!(GRAY_PROFILE_T_holds_lo == 22 && GRAY_PROFILE_T_holds_hi == 23);
};
