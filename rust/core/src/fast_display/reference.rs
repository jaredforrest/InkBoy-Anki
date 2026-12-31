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
        let mut error = unsafe { ssd1681_vendor_enable_mixed(d) };
        if error == 0 {
            error = unsafe { ssd1681_vendor_set_mixed_frames(d, 1) };
        }
        if error == 0 {
            error = unsafe { ssd1681_vendor_set_fast_transport(d, true) };
        }
        if error == 0 && gray {
            error = unsafe { ssd1681_vendor_gray_frame_rate(d, 7) };
        }
        if error == 0 && gray {
            error = unsafe { ssd1681_vendor_gray_strength(d, self.strength) };
        }
        if error == 0 && gray && self.waveform() != 0 {
            error = unsafe { ssd1681_vendor_gray_wave_mode(d, self.waveform()) };
        }
        if error == 0 && gray {
            self.applied_strength = self.strength;
            self.wave_applied = self.waveform();
            unsafe {
                (*self.gray).config = self.settings;
                (*self.gray).view = self.view;
            }
            self.attach_policy();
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
            unsafe { ssd1681_vendor_adopt(d, previous, FRAME) }
        } else {
            unsafe { ssd1681_vendor_full(d, frame, FRAME, &mut timing) }
        };
        if error == 0 && mode != Mode::Standard {
            error = self.enable_mixed(d, frame, mode, adopt);
        }
        if error != 0 {
            return error;
        }
        if mode != Mode::Standard && mode != Mode::Gray {
            unsafe {
                drive_counters_seed(self.drive, frame);
            }
        }
        if !adopt {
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
