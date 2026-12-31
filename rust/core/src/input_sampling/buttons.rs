use super::{AtomicBool, BACK, NEXT, PC, PREVIOUS, SELECT, Sampler, SeqCst};

#[derive(Clone, Copy)]
struct ButtonScan {
    now: i64,
    down: [bool; 2],
    gameplay: bool,
}

impl Sampler {
    fn sample_chord(&mut self, scan: ButtonScan, emit: &mut impl FnMut(u32)) {
        let ButtonScan {
            now,
            down,
            gameplay,
        } = scan;
        if down[0] && down[1] {
            if !self.chord {
                if gameplay {
                    emit(BACK);
                }
                self.chord = true;
                self.chord_reported = false;
            }
            if self.chord_started == 0 {
                self.chord_started = now;
            }
            if !self.chord_reported && now - self.chord_started >= 2_000_000 {
                emit(PC);
                self.chord_reported = true;
            }
        } else {
            self.chord_started = 0;
        }
    }

    fn sample_button(
        &mut self,
        i: usize,
        scan: ButtonScan,
        handled: &AtomicBool,
        emit: &mut impl FnMut(u32),
    ) {
        let ButtonScan {
            now,
            down,
            gameplay,
        } = scan;
        let raw = down[i];
        let mut b = self.board[i];
        if raw != b.raw {
            b.raw = raw;
            b.changed = now;
        }
        if now - b.changed >= 30_000 && b.stable != raw {
            b.stable = raw;
            if raw {
                b.pressed = now;
                handled.store(self.chord, SeqCst);
            } else if !handled.load(SeqCst) {
                emit(if i == 0 { SELECT } else { NEXT });
                handled.store(true, SeqCst);
            }
        }
        if self.chord {
            handled.store(true, SeqCst);
        }
        if b.stable && !handled.load(SeqCst) {
            if gameplay {
                emit(if i == 0 { SELECT } else { NEXT });
                handled.store(true, SeqCst);
            } else if now - b.pressed >= 700_000 {
                emit(if i == 0 { PREVIOUS } else { BACK });
                handled.store(true, SeqCst);
            }
        }
        self.board[i] = b;
    }
    pub(super) fn sample_buttons(
        &mut self,
        now: i64,
        down: [bool; 2],
        gameplay: bool,
        handled: &[AtomicBool; 2],
        mut emit: impl FnMut(u32),
    ) {
        let scan = ButtonScan {
            now,
            down,
            gameplay,
        };
        self.sample_chord(scan, &mut emit);
        for (i, flag) in handled.iter().enumerate() {
            self.sample_button(i, scan, flag, &mut emit);
        }
        if !down[0] && !down[1] && !self.board[0].stable && !self.board[1].stable {
            self.chord = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BUTTON, PAD};
    use super::*;

    #[test]
    fn short_press_and_chord_are_distinct() {
        let mut sampler = Sampler {
            board: [BUTTON; 2],
            wired: PAD,
            chord: false,
            chord_reported: false,
            chord_started: 0,
        };
        let handled = [AtomicBool::new(true), AtomicBool::new(true)];
        let mut events = [0; 4];
        let mut count = 0;
        let mut emit = |event| {
            events[count] = event;
            count += 1;
        };
        for (time, down) in [
            (1_000, [true, false]),
            (31_000, [true, false]),
            (50_000, [false, false]),
            (80_000, [false, false]),
            (100_000, [true, true]),
            (130_000, [true, true]),
            (2_100_000, [true, true]),
            (2_200_000, [true, true]),
            (2_300_000, [false, false]),
            (2_330_000, [false, false]),
        ] {
            sampler.sample_buttons(time, down, false, &handled, &mut emit);
        }
        assert_eq!(&events[..count], &[SELECT, PC]);
        assert!(!sampler.sampling_needed(false, &handled));
    }
}
