use super::{
    ANALOG_IDLE_US, Handle, MAX_UPDATES, Mode, Presenter, c_char, esp_err_to_name,
    esp_timer_get_time, fast_display_full, fast_display_gray_last_scans, fast_display_pending,
    fast_display_set_dither_pulses, fast_display_set_gray_game_view,
    fast_display_standard_last_scans, fast_display_update, ptr, ssd1681_create, ssd1681_destroy,
    ssd1681_power_on,
};

impl Presenter {
    pub(super) fn config(&self) -> Mode {
        unsafe { (self.config.mode)() }
    }
    pub(super) fn fail(&self) {
        unsafe {
            (self.config.on_fail)();
        }
    }
    pub(super) fn update_config(&mut self, config: Mode) {
        self.mode = config.mode;
        self.dither_black = config.dither_black;
        self.dither_white = config.dither_white;
    }
    pub(super) fn full(&self, display: Handle) -> i32 {
        let config = self.config();
        if config.mode == 0 {
            let error = unsafe {
                fast_display_set_dither_pulses(
                    config.dither_black.into(),
                    config.dither_white.into(),
                )
            };
            if error != 0 {
                return error;
            }
        }
        unsafe { fast_display_full(display, self.config.frame, config.mode) }
    }
    pub(super) fn close(&mut self) -> bool {
        let error = unsafe { ssd1681_destroy(self.display) };
        self.display = ptr::null_mut();
        self.analog = false;
        self.updates = 0;
        self.settling = 0;
        if error != 0 {
            self.fail();
        }
        error == 0
    }
    pub(super) fn pending(&self) -> u32 {
        unsafe { fast_display_pending(self.display) }
    }
    pub(super) fn activations(&self) -> u32 {
        match self.config().mode {
            2 => unsafe { fast_display_standard_last_scans() },
            1 => unsafe { fast_display_gray_last_scans() },
            _ => 1,
        }
    }
    pub(super) fn lifetime(&self) -> bool {
        self.updates >= MAX_UPDATES
    }
    pub(super) fn mode_changed(&self, config: Mode) -> bool {
        self.mode != config.mode
            || (config.mode == 0
                && (self.dither_black != config.dither_black
                    || self.dither_white != config.dither_white))
    }
    pub(super) fn present(&mut self, changed: bool) -> bool {
        unsafe {
            fast_display_set_gray_game_view(self.gray_source, self.gray_view);
        }
        let config = self.config();
        let started = unsafe { esp_timer_get_time() };
        let mut error = 0;
        let initial = self.display.is_null() || self.lifetime();
        if initial {
            if !self.close() {
                return false;
            }
            error = unsafe { ssd1681_create(ptr::null(), &mut self.display) };
            if error == 0 {
                error = unsafe { ssd1681_power_on(self.display) };
            }
        }
        let mode_changed = self.mode_changed(config);
        if error == 0 && (initial || mode_changed) {
            error = self.full(self.display);
            self.updates += 1;
            self.analog = false;
            self.settling = if error == 0 { self.pending() } else { 0 };
            self.update_config(config);
        } else if error == 0 {
            error = unsafe { fast_display_update(self.display, self.config.frame) };
            self.updates += self.activations();
            if error == 0 {
                self.analog = config.mode != 2;
            }
            self.settling = self.pending();
        }
        self.last_drive = unsafe { esp_timer_get_time() };
        if changed {
            log!(
                b'I',
                self.config.log_tag,
                c"PLAYER_MENU_DRAW,initial,%u,mode,%u,total_us,%lld",
                u32::from(initial),
                self.mode,
                self.last_drive - started
            );
        }
        if error != 0 {
            let name = unsafe { esp_err_to_name(error) };
            log!(
                b'E',
                self.config.log_tag,
                c"PLAYER_MENU_ERROR,initial,%u,mode,%u,error,%s",
                u32::from(initial),
                config.mode,
                name
            );
            self.close();
            self.fail();
        }
        error == 0
    }
    pub(super) fn deadline(&self) -> i64 {
        if self.settling != 0 {
            0
        } else if self.analog {
            self.last_drive + ANALOG_IDLE_US
        } else {
            i64::MAX
        }
    }
}
