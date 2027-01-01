use super::{
    FRAME, Handle, INVALID_ARG, Mode, PREVIOUS, State, Timing, c_char, drive_counters_seed,
    gray_plan_parallel_seed, gray_plan_parallel_target, ptr, ssd1681_vendor_adopt,
    ssd1681_vendor_enable_mixed, ssd1681_vendor_full, ssd1681_vendor_gray_frame_rate,
    ssd1681_vendor_gray_strength, ssd1681_vendor_gray_wave_mode, ssd1681_vendor_set_fast_transport,
    ssd1681_vendor_set_mixed_frames,
};

impl State {
    fn enable_mixed(&mut self, d: Handle, frame: *const u8, mode: Mode, adopt: bool) -> i32 {
        let gray = mode == Mode::Gray;
        // SAFETY: The reference transfer succeeded on this live controller before mixed mode setup.
        let mut error = unsafe { ssd1681_vendor_enable_mixed(d) };
        if error == 0 {
            // SAFETY: Mixed mode was enabled on the same controller and one frame is supported.
            error = unsafe { ssd1681_vendor_set_mixed_frames(d, 1) };
        }
        if error == 0 {
            // SAFETY: The live controller accepted the single-frame mixed configuration.
            error = unsafe { ssd1681_vendor_set_fast_transport(d, true) };
        }
        if error == 0 && gray {
            // SAFETY: Gray mode uses the calibrated controller rate after transport setup.
            error = unsafe { ssd1681_vendor_gray_frame_rate(d, 7) };
        }
        if error == 0 && gray {
            // SAFETY: The controller is configured for gray and strength comes from a validated preset.
            error = unsafe { ssd1681_vendor_gray_strength(d, self.strength) };
        }
        if error == 0 && gray && self.waveform() != 0 {
            // SAFETY: A nonzero validated adaptive waveform is applied only after successful gray setup.
            error = unsafe { ssd1681_vendor_gray_wave_mode(d, self.waveform()) };
        }
        if error == 0 && gray {
            self.applied_strength = self.strength;
            self.wave_applied = self.waveform();
            // SAFETY: Reference setup allocated an exclusive gray plan before enabling the controller.
            unsafe {
                (*self.gray).config = self.settings;
                (*self.gray).view = self.view;
            }
            self.attach_policy();
            // SAFETY: The configured plan retains its frame and optional game source through seeding.
            unsafe {
                gray_plan_parallel_seed(self.gray, frame);
                if !adopt {
                    gray_plan_parallel_target(self.gray, frame, self.game);
                }
            }
        }
        error
    }
    pub(super) fn start_reference(
        &mut self,
        d: Handle,
        frame: *const u8,
        mode: Mode,
        adopt: bool,
    ) -> i32 {
        if d.is_null() || frame.is_null() {
            return INVALID_ARG;
        }
        let mut timing = Timing::default();
        let previous = PREVIOUS.as_ptr();
        let error = self.prepare_reference(frame, mode, adopt);
        if error != 0 {
            return error;
        }
        let mut error = if adopt {
            // SAFETY: Adoption first copied the full reference into the guarded previous-frame buffer.
            unsafe { ssd1681_vendor_adopt(d, previous, FRAME) }
        } else {
            // SAFETY: The caller supplies a live controller and complete frame, with exclusive timing output.
            unsafe { ssd1681_vendor_full(d, frame, FRAME, &mut timing) }
        };
        if error == 0 && mode != Mode::Standard {
            error = self.enable_mixed(d, frame, mode, adopt);
        }
        if error != 0 {
            return error;
        }
        if mode != Mode::Standard && mode != Mode::Gray {
            // SAFETY: Dither setup allocated counters and the source frame is retained through seeding.
            unsafe {
                drive_counters_seed(self.drive, frame);
            }
        }
        if !adopt {
            // SAFETY: The guarded previous buffer holds FRAME bytes and copy permits overlapping sources.
            unsafe {
                ptr::copy(frame, previous, FRAME);
            }
        }
        self.owner = d;
        self.selected = mode;
        self.updates = 0;
        self.last_start = 0;
        if !adopt && mode != Mode::Standard {
            log!(
                c"PLAYER_DISPLAY_FULL,mode,%u,busy_us,%lld",
                mode,
                timing.busy
            );
        }
        0
    }
    fn prepare_reference(&mut self, frame: *const u8, mode: Mode, adopt: bool) -> i32 {
        self.owner = ptr::null_mut();
        self.prepared = false;
        self.standard_scans = 0;
        let previous = PREVIOUS.as_ptr();
        if adopt {
            // SAFETY: The caller lends an entire frame and the state lock reserves the previous-frame destination.
            unsafe {
                ptr::copy(frame, previous, FRAME);
            }
        }

        if mode == Mode::Standard {
            self.hold_pending = false;
            0
        } else {
            self.configure_memory(mode)
        }
    }
}
