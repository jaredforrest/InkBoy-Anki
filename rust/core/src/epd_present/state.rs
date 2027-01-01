use super::{
    ANALOG_IDLE_US, Handle, MAX_UPDATES, Mode, Presenter, c_char, esp_err_to_name,
    esp_timer_get_time, fast_display_full, fast_display_gray_last_scans, fast_display_pending,
    fast_display_set_dither_pulses, fast_display_set_gray_game_view,
    fast_display_standard_last_scans, fast_display_update, ptr, ssd1681_create, ssd1681_destroy,
    ssd1681_power_on,
};

pub(super) fn open(display: &mut Handle) -> i32 {
    // SAFETY: The caller supplies an empty slot. A null config selects defaults and success yields a live handle.
    unsafe {
        let result = ssd1681_create(ptr::null(), display);
        if result == 0 { ssd1681_power_on(*display) } else { result }
    }
}

impl Presenter {
    pub(super) fn config(&self) -> Mode {
        // SAFETY: Presenter construction installs a mode callback callable by the display task.
        unsafe { (self.config.mode)() }
    }
    pub(super) fn fail(&self) {
        // SAFETY: The registered failure callback signals the session without borrowing the presenter.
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
            // SAFETY: Both pulse counts widen to the driver type and are range checked by the setter.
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
        // SAFETY: The caller holds an active driver and the configured full frame is retained through refresh.
        unsafe { fast_display_full(display, self.config.frame, config.mode) }
    }
    pub(super) fn close(&mut self) -> bool {
        // SAFETY: The presenter owns any live handle and destroy also accepts null.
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
        // SAFETY: The driver accepts the current display or null when no session is active.
        unsafe { fast_display_pending(self.display) }
    }
    pub(super) fn activations(&self) -> u32 {
        match self.config().mode {
            // SAFETY: The display owner reads the last completed standard scan count by value.
            2 => unsafe { fast_display_standard_last_scans() },
            // SAFETY: The display owner reads the gray scan count before another update can start.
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
        // SAFETY: The configured source is either cleared or still covers its registered packed view.
        unsafe {
            fast_display_set_gray_game_view(self.gray_source, self.gray_view);
        }
        let config = self.config();
        let started = esp_timer_get_time();
        let mut error = 0;
        let initial = self.display.is_null() || self.lifetime();
        if initial {
            if !self.close() {
                return false;
            }
            error = open(&mut self.display);
        }
        let mode_changed = self.mode_changed(config);
        if error == 0 && (initial || mode_changed) {
            error = self.full(self.display);
            self.updates += 1;
            self.analog = false;
            self.settling = if error == 0 { self.pending() } else { 0 };
            self.update_config(config);
        } else if error == 0 {
            // SAFETY: An existing session retains its powered handle and full configured frame.
            error = unsafe { fast_display_update(self.display, self.config.frame) };
            self.updates += self.activations();
            if error == 0 {
                self.analog = config.mode != 2;
            }
            self.settling = self.pending();
        }
        self.last_drive = esp_timer_get_time();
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
            // SAFETY: The platform error table supplies a static terminated diagnostic string.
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
