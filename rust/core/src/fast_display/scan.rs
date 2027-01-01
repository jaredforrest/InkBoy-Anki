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
            // SAFETY: The active mixed driver borrows two prepared frame masks and exclusive timing output.
            return unsafe { ssd1681_vendor_mixed_scan(d, b, w, FRAME, timing) };
        }
        let mut any = 0;
        // SAFETY: The live plan owns a complete weak eligibility mask read by the scan.
        let eligibility = unsafe { ptr::addr_of!((*self.gray).weak_wl).cast::<u8>() };
        // SAFETY: Enabling the waveform reserves two consecutive frame lengths for separate outputs.
        let special = unsafe { self.weak.add(FRAME) };
        for i in 0..FRAME / 4 {
            // SAFETY: Each index covers four bytes in each frame-sized mask and the two outputs are disjoint.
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
            // SAFETY: With no eligible weak pixels the original masks remain valid for the mixed driver.
            unsafe { ssd1681_vendor_mixed_scan(d, b, w, FRAME, timing) }
        } else {
            // SAFETY: The waveform driver reads both newly split masks and the unchanged white mask synchronously.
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
            // SAFETY: The live plan prepares four distinct masks from the retained frame and optional view.
            unsafe {
                gray_plan_parallel_prepare_pair(
                    self.gray, frame, self.game, black, white, fb, fw, holds,
                )
            }
        } else {
            // SAFETY: The gray session has a plan and borrows two separate writable frame masks.
            unsafe { gray_plan_parallel_prepare(self.gray, frame, self.game, black, white) }
        };
        if immediate && !self.game.is_null() {
            // SAFETY: The dose contract retains source masks and pair preparation has finished before mutation.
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
        // SAFETY: The planner finished preparation and still belongs to this guarded gray session.
        if unsafe { (*self.gray).pending } == 0 && !self.hold_pending {
            return None;
        }
        let mut follow_driven = 0;
        if immediate && driven != 0 {
            for i in 0..FRAME / 4 {
                // SAFETY: Pair preparation initialized both full masks and each index reads one in-bounds word.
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
            // SAFETY: The current controller is active and timing is exclusively borrowed across power down.
            error = unsafe { ssd1681_analog_power(d, false, timing) };
            log!(
                c"PLAYER_GRAY_STRENGTH_OFF,error,%d,activation_us,%lld",
                error,
                timing.activation
            );
            if error == 0 {
                // SAFETY: The controller powered down successfully and the setter validated this strength.
                error = unsafe { ssd1681_vendor_gray_strength(d, strength) };
            }
            if error == 0 {
                self.applied_strength = strength;
                log!(c"PLAYER_GRAY_STRENGTH,preset,%u", strength);
            }
        }
        if error == 0 && self.wave_applied != self.waveform() {
            // SAFETY: The gray controller remains live while switching waveforms with exclusive timing output.
            error = unsafe { ssd1681_analog_power(d, false, timing) };
            if error == 0 {
                // SAFETY: Analog power is off and the requested waveform passed adaptive validation.
                error = unsafe { ssd1681_vendor_gray_wave_mode(d, self.waveform()) };
            }
            if error == 0 {
                self.wave_applied = self.waveform();
            }
        }
        if error == 0 && self.prepared {
            // SAFETY: The prepared controller resumed only after successful strength and waveform setup.
            error = unsafe { ssd1681_vendor_mixed_resume(d, timing) };
        }
        error
    }
}
