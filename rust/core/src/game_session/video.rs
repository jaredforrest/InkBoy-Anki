use super::{CURRENT, GameVideo, display_config_set_game_video, game_video_save};
use super::{
    DisplayConfig, IMAGE_PERIOD, c_char, display_config_get, display_config_recovery,
    gb_video_convert_fast, gb_video_prepare_gray, gray_settings_ui_load, ptr, screen_packed_image,
};
use crate::{
    display_preset::{Preset, display_preset_copy_active},
    fast_display::{
        fast_display_set_gray_game, fast_display_set_gray_game_view, fast_display_set_gray_holds,
        fast_display_set_gray_immediate,
    },
    game_view::{game_view_convert_fast, game_view_prepare_gray, game_view_scale},
    gray_recovery::{
        GrayRecovery, gray_recovery_create, gray_recovery_destroy, gray_recovery_frame,
    },
    viewport::FILL,
};

pub(super) fn convert(video: *mut u8, packed: *const u8, panel: *mut u8) -> u32 {
    let config = display_config_get();
    // SAFETY: The player retains distinct packed, video and panel buffers across conversion and refresh.
    unsafe {
        match (config.border == 3, config.mode == 1) {
            (true, true) => {
                let scaled = game_view_scale(packed);
                fast_display_set_gray_game_view(scaled, FILL);
                game_view_prepare_gray(scaled, panel)
            }
            (true, false) => {
                let scaled = game_view_scale(packed);
                fast_display_set_gray_game(ptr::null());
                game_view_convert_fast(scaled, panel)
            }
            (false, true) => {
                fast_display_set_gray_game(packed);
                gb_video_prepare_gray(video, packed, panel)
            }
            (false, false) => {
                fast_display_set_gray_game(ptr::null());
                gb_video_convert_fast(video, packed, panel)
            }
        }
    }
}

pub(super) fn start(config: &DisplayConfig) -> *mut GrayRecovery {
    // SAFETY: The display owns the packed image and keeps config live while recovery copies its tuning.
    unsafe {
        let Some(tuning) = display_config_recovery(config).as_ref() else {
            return ptr::null_mut();
        };
        #[cfg(not(target_arch = "xtensa"))]
        {
            super::fixtures::TUNING = Some(*tuning);
        }
        let recovery = gray_recovery_create(screen_packed_image(), tuning, config.scene_refresh);
        if recovery.is_null() {
            log!(b'W', c"PLAYER_RECOVERY_UNAVAILABLE");
            return recovery;
        }
        let mut preset: Preset = core::mem::zeroed();
        if display_preset_copy_active(1, &mut preset) {
            // During recovery enable immediate updates and clear holds 4 and 8.
            let mask = u16::from_le_bytes([preset.gray[22], preset.gray[23]]) & !0x110;
            fast_display_set_gray_immediate(1);
            fast_display_set_gray_holds(u32::from(mask));
            log!(b'I',c"PLAYER_RECOVERY,graphics,%u,scene_refresh,%u,black,%u,light_halves,%u,dark_halves,%u",
                    config.graphics, u32::from(config.scene_refresh), u32::from(tuning.black_pulses),
                    u32::from(tuning.light_halves), u32::from(tuning.dark_halves));
        }
        recovery
    }
}
pub(super) fn recover(recovery: *mut GrayRecovery, packed: *mut u8) {
    // SAFETY: Active recovery and the packed image remain owned by this display throughout the frame.
    if !recovery.is_null() && unsafe { gray_recovery_frame(recovery, packed) } {
        #[cfg(not(target_arch = "xtensa"))]
        // SAFETY: The single-threaded simulator counts recovery launches between fixture observations.
        unsafe {
            super::fixtures::LAUNCHES += 1;
        }
    }
}
pub(super) fn stop(recovery: *mut GrayRecovery) {
    if !recovery.is_null() {
        // SAFETY: The owner destroys its recovery once after the last frame, including null on failed setup.
        unsafe {
            gray_recovery_destroy(recovery);
            gray_settings_ui_load();
        }
    }
}
pub(super) fn next_image(deadline: i64, now: i64) -> i64 {
    if deadline == 0 {
        return now + IMAGE_PERIOD;
    }
    if now < deadline {
        return deadline;
    }
    deadline + ((now - deadline) / IMAGE_PERIOD + 1) * IMAGE_PERIOD
}

/// # Safety
/// video must remain initialized through persistence and application of the settings.
#[unsafe(no_mangle)]
unsafe extern "C" fn game_session_set_video(video: *const GameVideo) -> i32 {
    // SAFETY: The caller lends a complete video configuration while the application owns CURRENT.
    let error = unsafe { game_video_save((&raw const CURRENT).cast(), video) };
    if error == 0 {
        // SAFETY: The accepted configuration is still live and the setter copies it synchronously.
        unsafe { display_config_set_game_video(video) }
    }
    error
}
