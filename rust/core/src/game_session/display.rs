use super::*;
use crate::{
    fast_display::*,
    gray_recovery::GrayRecovery,
    player_fps::*,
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
        self.queue(unsafe { esp_timer_get_time() });
        let now = unsafe { esp_timer_get_time() };
        let rows = self.sample(now);
        let fps =
            self.config.show_fps && player_fps_poll(&mut self.fps, unsafe { esp_timer_get_time() });
        if fps {
            unsafe { screen_draw_fps(self.panel.cast(), self.fps.tenths, self.config.border) }
        }
        if rows != 0 || fps {
            self.last_change = now
        }
        let mut pending = fast_display_pending(self.d);
        if rows != 0 || fps || pending != 0 {
            let error = unsafe { fast_display_update(self.d, self.panel) };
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
