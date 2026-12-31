use super::{
    BLACK, EMPTY_DOSES, FOLLOW_BLACK, FOLLOW_WHITE, FRAME, Handle, Scans, State, Timing, WHITE,
    c_char, gray_doses_apply, gray_plan_parallel_prepare, gray_plan_parallel_prepare_pair, ptr,
    ssd1681_analog_power, ssd1681_vendor_gray_strength, ssd1681_vendor_gray_wave_mode,
    ssd1681_vendor_gray_wave_scan, ssd1681_vendor_mixed_resume, ssd1681_vendor_mixed_scan,
};
impl State {
    pub(super) fn gray_scan(
        &self,
        d: Handle,
        b: *const u8,
        w: *const u8,
        timing: &mut Timing,
    ) -> i32 {
        if self.waveform() == 0 {
            return unsafe { ssd1681_vendor_mixed_scan(d, b, w, FRAME, timing) };
        }
        let mut any = 0;
        let eligibility = unsafe { ptr::addr_of!((*self.gray).weak_wl).cast::<u8>() };
        let special = unsafe { self.weak.add(FRAME) };
        for i in 0..FRAME / 4 {
            unsafe {
                let bits = b.cast::<u32>().add(i).read_unaligned();
                let eligible = eligibility.cast::<u32>().add(i).read_unaligned();
                let weak = bits & eligible;
                self.weak.cast::<u32>().add(i).write_unaligned(bits & !weak);
                special.cast::<u32>().add(i).write_unaligned(weak);
                any |= weak;
            }
        }
        if any == 0 {
            unsafe { ssd1681_vendor_mixed_scan(d, b, w, FRAME, timing) }
        } else {
            unsafe { ssd1681_vendor_gray_wave_scan(d, self.weak, w, special, FRAME, timing) }
        }
    }
    pub(super) fn prepare_gray(&mut self, frame: *const u8) -> Option<(u32, u32)> {
        let immediate = self.immediate;
        let holds = self.holds;
        let black = BLACK.as_ptr();
        let white = WHITE.as_ptr();
        let fb = FOLLOW_BLACK.as_ptr();
        let fw = FOLLOW_WHITE.as_ptr();
        let driven = if immediate {
            unsafe {
                gray_plan_parallel_prepare_pair(
                    self.gray, frame, self.game, black, white, fb, fw, holds,
                )
            }
        } else {
            unsafe { gray_plan_parallel_prepare(self.gray, frame, self.game, black, white) }
        };
        if immediate && !self.game.is_null() {
            unsafe {
                gray_doses_apply(
                    self.gray,
                    &self.doses,
                    &Scans {
                        black,
                        white,
                        follow_black: fb,
                        follow_white: fw,
                    },
                );
            }
        }
        self.doses = EMPTY_DOSES;
        if unsafe { (*self.gray).pending } == 0 && !self.hold_pending {
            return None;
        }
        let mut follow_driven = 0;
        if immediate && driven != 0 {
            for i in 0..FRAME / 4 {
                follow_driven += unsafe {
                    (fb.cast::<u32>().add(i).read_unaligned()
                        | fw.cast::<u32>().add(i).read_unaligned())
                    .count_ones()
                };
            }
        }
        Some((driven, follow_driven))
    }
    pub(super) fn resume_gray(&mut self, d: Handle, timing: &mut Timing) -> i32 {
        let mut error = 0;
        let strength = self.strength;
        if self.applied_strength != strength {
            log!(
                c"PLAYER_GRAY_STRENGTH_BEGIN,from,%u,to,%u",
                self.applied_strength,
                strength
            );
            error = unsafe { ssd1681_analog_power(d, false, timing) };
            log!(
                c"PLAYER_GRAY_STRENGTH_OFF,error,%d,activation_us,%lld",
                error,
                timing.activation
            );
            if error == 0 {
                error = unsafe { ssd1681_vendor_gray_strength(d, strength) };
            }
            if error == 0 {
                self.applied_strength = strength;
                log!(c"PLAYER_GRAY_STRENGTH,preset,%u", strength);
            }
        }
        if error == 0 && self.wave_applied != self.waveform() {
            error = unsafe { ssd1681_analog_power(d, false, timing) };
            if error == 0 {
                error = unsafe { ssd1681_vendor_gray_wave_mode(d, self.waveform()) };
            }
            if error == 0 {
                self.wave_applied = self.waveform();
            }
        }
        if error == 0 && self.prepared {
            error = unsafe { ssd1681_vendor_mixed_resume(d, timing) };
        }
        error
    }
}
