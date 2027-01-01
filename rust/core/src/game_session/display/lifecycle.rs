use super::{
    DIRTY, Display, PACKED_BYTES, PlayerFps, c_char, display_config_get,
    display_config_set_playing, esp_timer_get_time, fast_display_finish, game_audio_set_playing,
    input_connected, input_hardware_event, input_set_gameplay, pause, pause_core, player_fps_reset,
    ptr, screen_draw_fps, screen_draw_hud, screen_fail, screen_failed, screen_full_refresh,
    screen_packed_image, screen_panel, screen_take_display, screen_video, snapshot, ssd1681_create,
    ssd1681_destroy, ssd1681_enable_continuous_play, ssd1681_power_on, start_completed_frames,
    uxTaskPriorityGet, vTaskPrioritySet, video,
};
fn exit_reason() -> u32 {
    #[cfg(feature = "physical-test")]
    if let Some(reason) = super::super::benchmark::reason() {
        return reason;
    }
    // SAFETY: The player task consumes input events and checks the controller outside interrupt context.
    unsafe {
        if input_hardware_event() != 0 {
            1
        } else if input_connected() {
            0
        } else {
            3
        }
    }
}

impl Display {
    fn begin(&mut self) -> i32 {
        // SAFETY: The screen lends its panel and video buffers for play and creation writes to an empty handle.
        unsafe {
            let mut error = ssd1681_create(ptr::null(), &mut self.d);
            if error == 0 {
                error = ssd1681_enable_continuous_play(self.d)
            }
            self.last_change = esp_timer_get_time();
            self.last_save = self.last_change;
            screen_draw_hud(self.panel.cast(), self.config.border);
            if self.config.show_fps {
                screen_draw_fps(self.panel.cast(), 0, self.config.border)
            }
            ptr::write_bytes(self.video, 0, PACKED_BYTES + 1);
            crate::game_view::game_view_reset();
            snapshot();
            video::convert(self.video, self.packed, self.panel);
            self.recovery = video::start(&self.config);
            if error == 0 {
                error = ssd1681_power_on(self.d)
            }
            if error == 0 {
                error = screen_full_refresh(self.d);
                self.activations += 1
            }
            player_fps_reset(&mut self.fps, esp_timer_get_time());
            DIRTY.store(true, core::sync::atomic::Ordering::SeqCst);
            game_audio_set_playing(error == 0);
            input_set_gameplay(true);
            pause(false);
            error
        }
    }
    fn end(&mut self, mut error: i32, reason: u32) {
        // SAFETY: The display owns recovery and the driver until successful transfer clears its handle.
        unsafe {
            input_set_gameplay(false);
            pause_core();
            video::stop(self.recovery);
            self.recovery = ptr::null_mut();
            if error == 0 && !screen_failed() {
                if screen_take_display(self.d, self.activations, self.analog) {
                    self.d = ptr::null_mut()
                } else {
                    error = fast_display_finish(self.d, self.panel)
                }
            }
            // Hand over before changing mode so the menus clean the panel only once.
            display_config_set_playing(false);
            let off = ssd1681_destroy(self.d);
            if error == 0 {
                error = off
            }
            if error != 0 {
                screen_fail()
            }
            log!(
                b'I',
                c"PLAYER_SESSION_END,reason,%u,custom,%u,activations,%u,error,%d",
                reason,
                self.custom,
                self.activations,
                error
            );
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn game_session_play() -> u32 {
    display_config_set_playing(true);
    // SAFETY: Playing mode reserves all three screen buffers until display.end hands them back.
    let (panel, packed, video) = unsafe { (screen_panel(), screen_packed_image(), screen_video()) };
    let mut display = Display {
        panel,
        packed,
        video,
        config: display_config_get(),
        d: ptr::null_mut(),
        recovery: ptr::null_mut(),
        last_save: 0,
        last_change: 0,
        next: 0,
        activations: 0,
        custom: 0,
        analog: false,
        fps: PlayerFps::default(),
    };
    // SAFETY: The null FreeRTOS handle denotes this running task.
    let priority = unsafe { uxTaskPriorityGet(ptr::null_mut()) };
    // SAFETY: The current player task uses the configured gameplay priority within the platform range.
    unsafe { vTaskPrioritySet(ptr::null_mut(), 20) }
    start_completed_frames();
    let mut reason = 1;
    let mut error = display.begin();
    while error == 0 && !screen_failed() {
        let requested = exit_reason();
        if requested != 0 {
            reason = requested;
            break;
        }
        error = display.update();
    }
    display.end(error, reason);
    // SAFETY: Restore the same task's saved priority after the display handoff.
    unsafe { vTaskPrioritySet(ptr::null_mut(), priority) }
    reason
}
