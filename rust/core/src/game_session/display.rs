use super::{
    DEADLINE, DIRTY, DisplayConfig, Handle, PACKED_BYTES, c_char, display_config_get,
    display_config_set_playing, esp_timer_get_time, game_audio_set_playing, input_connected,
    input_hardware_event, input_set_gameplay, pause, pause_core, ptr, saves, screen_fail,
    screen_failed, screen_full_refresh, screen_packed_image, screen_panel,
    screen_partial_activations, screen_take_display, screen_video, snapshot, ssd1681_create,
    ssd1681_destroy, ssd1681_enable_continuous_play, ssd1681_power_on, start_completed_frames,
    uxTaskPriorityGet, vTaskPrioritySet, video,
};
use crate::{
    fast_display::{
        analog_off, fast_display_finish, fast_display_pending, fast_display_update,
        fast_display_wait_slot,
    },
    gray_recovery::GrayRecovery,
    player_fps::{PlayerFps, player_fps_poll, player_fps_presented, player_fps_reset},
    screen_draw::{screen_draw_fps, screen_draw_hud},
};

struct Display {
    panel: *mut u8,
    packed: *mut u8,
    video: *mut u8,
    config: DisplayConfig,
    d: Handle,
    recovery: *mut GrayRecovery,
    last_change: i64,
    last_save: i64,
    next: i64,
    activations: u32,
    custom: u32,
    analog: bool,
    fps: PlayerFps,
}
mod lifecycle;
pub use lifecycle::game_session_play;

impl Display {
    fn drive(&self) -> *const c_char {
        match self.config.mode {
            1 => c"GRAY",
            2 => c"STANDARD",
            _ => c"DITHER",
        }
        .as_ptr()
    }
    fn sample(&mut self, now: i64) -> u32 {
        if now < self.next {
            return 0;
        }
        snapshot();
        video::recover(self.recovery, self.packed);
        let rows = video::convert(self.video, self.packed, self.panel);
        log!(
            b'I',
            c"PLAYER_%s_SAMPLE,due_us,%lld,start_us,%lld,ready_us,%lld",
            self.drive(),
            self.next,
            now,
            esp_timer_get_time()
        );
        self.next = video::next_image(self.next, now);
        DEADLINE.with(|d| *d = self.next);
        log!(
            b'I',
            c"PLAYER_%s_IMAGE,mode,%u,rows,%u,time_us,%lld",
            self.drive(),
            self.config.mode,
            rows,
            now
        );
        rows
    }
    fn queue(&mut self, now: i64) {
        // SAFETY: The application only replaces the cartridge and battery size outside the display loop.
        if unsafe { saves::BATTERY } != 0 && now - self.last_save >= 60_000_000 {
            if !saves::request(false) {
                log!(b'W', c"SAVE_QUEUE_FAILED");
            }
            self.last_save = now;
        }
    }
    fn update(&mut self) -> i32 {
        // Wait before sampling so panel delays don't stale the snapshot.
        fast_display_wait_slot(self.d, self.next);
        self.queue(esp_timer_get_time());
        let now = esp_timer_get_time();
        let rows = self.sample(now);
        let fps = self.config.show_fps && player_fps_poll(&mut self.fps, esp_timer_get_time());
        if fps {
            // SAFETY: The display owns a full writable panel through the synchronous overlay draw.
            unsafe { screen_draw_fps(self.panel.cast(), self.fps.tenths, self.config.border) }
        }
        if rows != 0 || fps {
            self.last_change = now
        }
        let mut pending = fast_display_pending(self.d);
        if rows != 0 || fps || pending != 0 {
            // SAFETY: The active display handle and panel are retained until end completes handoff.
            let error = unsafe { fast_display_update(self.d, self.panel) };
            // SAFETY: The display task reads the activation count immediately after its update.
            let attempts = unsafe { screen_partial_activations() };
            self.activations += attempts;
            self.custom += attempts;
            if error != 0 {
                return error;
            }
            if rows != 0 && self.config.show_fps {
                player_fps_presented(&mut self.fps)
            }
            self.analog = self.config.mode != 2;
            pending = fast_display_pending(self.d);
            if pending == 0 {
                log!(
                    b'I',
                    c"PLAYER_%s_SETTLED,custom_total,%u",
                    self.drive(),
                    self.custom
                );
            }
        }
        // Retain both RAM planes and the LUT when idling.
        if rows == 0 && pending == 0 && self.analog && now - self.last_change >= 750_000 {
            self.analog = false;
            return analog_off(self.d);
        }
        0
    }
}
