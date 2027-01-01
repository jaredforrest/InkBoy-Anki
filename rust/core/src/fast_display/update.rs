use super::{
    BLACK, FRAME, Handle, INVALID_ARG, INVALID_STATE, Mode, PREVIOUS, State, Timing, WHITE, c_char,
    delay, drive_counters_complete, drive_counters_prepare, drive_period, now, ptr, slice,
    ssd1681_vendor_mixed_resume, ssd1681_vendor_mixed_scan, ssd1681_vendor_partial,
};

impl State {
    pub(super) fn update(&mut self, d: Handle, frame: *const u8) -> i32 {
        if d.is_null() || frame.is_null() {
            return INVALID_ARG;
        }
        if d != self.owner {
            return INVALID_STATE;
        }
        let previous = PREVIOUS.as_ptr();
        // SAFETY: The state guard keeps the previous buffer stable and the caller lends a full readable frame.
        let unchanged = unsafe {
            slice::from_raw_parts(previous, FRAME) == slice::from_raw_parts(frame, FRAME)
        };
        if self.selected == Mode::Standard {
            return self.standard_update(d, frame, previous, unchanged);
        }
        if self.selected == Mode::Gray {
            return self.gray_update(d, frame);
        }
        // SAFETY: The selected dither session allocated drive counters before recording its owner.
        if !self.hold_pending && unsafe { (*self.drive).pending_pixels } == 0 && unchanged {
            return 0;
        }
        if self.last_start != 0 {
            delay(self.last_start + drive_period(self.selected) - now());
        }
        self.dither_update(d, frame, previous)
    }
    fn standard_update(
        &mut self,
        d: Handle,
        frame: *const u8,
        previous: *mut u8,
        unchanged: bool,
    ) -> i32 {
        self.standard_scans = 0;
        if unchanged {
            return 0;
        }
        let error = if self.updates >= 30 {
            self.start_reference(d, frame, self.selected, false)
        } else {
            let mut timing = Timing::default();
            // SAFETY: The live standard controller consumes one complete frame with a local timing output.
            let error = unsafe { ssd1681_vendor_partial(d, frame, FRAME, &mut timing) };
            if error == 0 {
                // SAFETY: Successful upload permits replacing the guarded previous image with all FRAME bytes.
                unsafe {
                    ptr::copy(frame, previous, FRAME);
                }
                self.updates += 1;
            }
            error
        };
        if error != 0 {
            self.owner = ptr::null_mut();
            return error;
        }
        self.standard_scans = 1;
        0
    }

    fn dither_update(&mut self, d: Handle, frame: *const u8, previous: *mut u8) -> i32 {
        let start = now();
        let was_prepared = self.prepared;
        let mut timing = Timing::default();
        let mut error = 0;
        if self.prepared {
            // SAFETY: A prepared dither controller retains its mixed state between scans.
            error = unsafe { ssd1681_vendor_mixed_resume(d, &mut timing) };
        }
        let activation = now();
        let gap = if self.last_start != 0 {
            activation - self.last_start
        } else {
            0
        };
        let delivered = self.deliver_dither(d, frame, &mut timing, error);
        let (driven, masks_done, delivered) = match delivered {
            Ok(v) => v,
            Err(code) => return code,
        };
        self.hold_pending = driven != 0;
        if driven == 0 {
            log!(c"PLAYER_DITHER_HOLD_END,mode,%u", self.selected as u32);
        }
        let cost = now() - activation + 2000;
        if was_prepared && cost > self.scan_cost {
            self.scan_cost = cost;
        }
        log!(c"PLAYER_DITHER_DRIVE,mode,%u,black,%u,white,%u,driven,%u,pending_pixels,%u,prepare_us,%lld,\
            transport_us,%lld,complete_us,%lld",
            self.selected as u32, self.dither_black, self.dither_white, driven,
            // SAFETY: The guarded drive counters remain initialized after successful scan completion.
            unsafe{(*self.drive).pending_pixels}, masks_done - activation, delivered - masks_done, now() - delivered);
        // SAFETY: The frame and guarded previous image span FRAME bytes and copy allows overlap.
        unsafe {
            ptr::copy(frame, previous, FRAME);
        }
        self.prepared = true;
        self.last_start = activation;
        self.updates += 1;
        log!(
            c"PLAYER_DITHER_SCAN,start_us,%lld,end_us,%lld,driven,%u",
            activation,
            now(),
            driven
        );
        log!(
            c"PLAYER_DISPLAY_UPDATE,mode,%u,n,%u,driven,%u,gap_us,%lld,busy_us,%lld,total_us,%lld",
            self.selected as u32,
            self.updates,
            driven,
            gap,
            timing.busy,
            now() - start
        );
        0
    }

    fn deliver_dither(
        &mut self,
        d: Handle,
        frame: *const u8,
        timing: &mut Timing,
        mut error: i32,
    ) -> Result<(u32, i64, i64), i32> {
        let black = BLACK.as_ptr();
        let white = WHITE.as_ptr();
        // SAFETY: Dither mode owns the counters and prepares two separate writable masks from the live frame.
        let driven = unsafe {
            drive_counters_prepare(
                self.drive,
                frame,
                self.dither_black,
                self.dither_white,
                black,
                white,
            )
        };
        let masks_done = now();
        if error == 0 {
            // SAFETY: Preparation completed and both frame masks remain live for synchronous transfer.
            error = unsafe { ssd1681_vendor_mixed_scan(d, black, white, FRAME, timing) };
        }
        if error != 0 {
            self.owner = ptr::null_mut();
            return Err(error);
        }
        let delivered = now();
        // SAFETY: Accounting runs after transport with the same counters and prepared masks.
        unsafe {
            drive_counters_complete(self.drive, black, white);
        }
        Ok((driven, masks_done, delivered))
    }
}
