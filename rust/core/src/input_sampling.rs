//! Level-button debounce, hold and chord recognition in the input watcher.
use crate::exclusive::Exclusive;
use core::sync::atomic::{AtomicBool, Ordering::SeqCst};
const SELECT: u32 = 2;
const NEXT: u32 = 1;
const PREVIOUS: u32 = 3;
const BACK: u32 = 4;
const PC: u32 = 5;
#[derive(Clone, Copy)]
struct Button {
    raw: bool,
    stable: bool,
    changed: i64,
    pressed: i64,
}
#[derive(Clone, Copy)]
struct Pad {
    raw: u8,
    stable: u8,
    changed: i64,
    fault: bool,
}
const BUTTON: Button = Button {
    raw: false,
    stable: false,
    changed: 0,
    pressed: 0,
};
const PAD: Pad = Pad {
    raw: 0,
    stable: 0,
    changed: 0,
    fault: false,
};
struct Sampler {
    board: [Button; 2],
    wired: Pad,
    chord: bool,
    chord_reported: bool,
    chord_started: i64,
}

static SAMPLER: Exclusive<Sampler> = Exclusive::new(Sampler {
    board: [BUTTON; 2],
    wired: PAD,
    chord: false,
    chord_reported: false,
    chord_started: 0,
});
static HANDLED: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];
static QUIET: AtomicBool = AtomicBool::new(false);
unsafe extern "C" {
    fn inkboy_input_button_down(index: u32) -> bool;
    fn inkboy_input_wired_int_low() -> bool;
    fn inkboy_input_gameplay() -> bool;
    fn inkboy_input_enqueue(event: u32);
    fn inkboy_input_log_wired_failure();
    fn wired_pad_active() -> bool;
    fn wired_pad_read(pressed: *mut u8) -> i32;
    fn wired_pad_publish(pressed: u8);
    fn input_notify();
    fn esp_timer_get_time() -> i64;
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_input_reset_sampling() {
    let Some(mut sampler) = SAMPLER.try_lock() else {
        return;
    };
    sampler.wired = PAD;
    sampler.chord = false;
    sampler.chord_reported = false;
    sampler.chord_started = 0;
    for (i, button) in sampler.board.iter_mut().enumerate() {
        // SAFETY: GPIO sampling is provided by the platform bridge.
        let down = unsafe { inkboy_input_button_down(i as u32) };
        *button = Button {
            raw: down,
            stable: down,
            ..BUTTON
        };
        HANDLED[i].store(true, SeqCst);
    }
    QUIET.store(!sampler.board[0].raw && !sampler.board[1].raw, SeqCst);
}

#[unsafe(no_mangle)]
pub extern "C" fn inkboy_input_button_raw(index: u32) -> bool {
    SAMPLER
        .try_lock()
        .and_then(|s| s.board.get(index as usize).map(|b| b.raw))
        .unwrap_or(false)
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_input_handled() {
    for handled in &HANDLED {
        handled.store(true, SeqCst);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_input_quiet() -> bool {
    QUIET.load(SeqCst)
}
impl Sampler {
    fn sampling_needed(&self, wired_int_low: bool, handled: &[AtomicBool; 2]) -> bool {
        if self.wired.raw != self.wired.stable || (self.wired.fault && wired_int_low) {
            return true;
        }
        self.board
            .iter()
            .zip(handled)
            .any(|(b, h)| b.raw != b.stable || (b.stable && !h.load(SeqCst)))
            || (self.board[0].raw && self.board[1].raw && !self.chord_reported)
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn inkboy_input_sampling_needed() -> bool {
    SAMPLER
        .try_lock()
        .is_none_or(|s| s.sampling_needed(unsafe { inkboy_input_wired_int_low() }, &HANDLED))
}
fn sample_pad(sampler: &mut Sampler, now: i64) {
    unsafe {
        if !wired_pad_active() {
            return;
        }
        let mut raw = 0;
        if wired_pad_read(&mut raw) != 0 {
            if sampler.wired.fault {
                return;
            }
            inkboy_input_log_wired_failure();
            sampler.wired.fault = true;
            sampler.wired.raw = 0;
            sampler.wired.stable = 0;
            wired_pad_publish(0);
            input_notify();
            return;
        }
        sampler.wired.fault = false;
        if raw != sampler.wired.raw {
            sampler.wired.raw = raw;
            sampler.wired.changed = now;
        }
        if now - sampler.wired.changed >= 8000 && sampler.wired.stable != raw {
            sampler.wired.stable = raw;
            wired_pad_publish(raw);
            input_notify();
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn input_sample_hardware() {
    let Some(mut sampler) = SAMPLER.try_lock() else {
        return;
    };
    let now = unsafe { esp_timer_get_time() };
    sample_pad(&mut sampler, now);
    let down = unsafe { [inkboy_input_button_down(0), inkboy_input_button_down(1)] };
    let gameplay = unsafe { inkboy_input_gameplay() };
    sampler.sample_buttons(now, down, gameplay, &HANDLED, |event| unsafe {
        inkboy_input_enqueue(event)
    });
    QUIET.store(
        !down[0]
            && !down[1]
            && sampler.wired.stable == 0
            && !sampler.sampling_needed(unsafe { inkboy_input_wired_int_low() }, &HANDLED),
        SeqCst,
    );
}

impl Sampler {
    fn sample_buttons(
        &mut self,
        now: i64,
        down: [bool; 2],
        gameplay: bool,
        handled: &[AtomicBool; 2],
        mut emit: impl FnMut(u32),
    ) {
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
        for i in 0..2 {
            let mut b = self.board[i];
            let raw = down[i];
            if raw != b.raw {
                b.raw = raw;
                b.changed = now;
            }
            if now - b.changed >= 30_000 && b.stable != raw {
                b.stable = raw;
                if raw {
                    b.pressed = now;
                    handled[i].store(self.chord, SeqCst);
                } else if !handled[i].load(SeqCst) {
                    emit(if i == 0 { SELECT } else { NEXT });
                    handled[i].store(true, SeqCst);
                }
            }
            if self.chord {
                handled[i].store(true, SeqCst);
            }
            if b.stable && !handled[i].load(SeqCst) {
                if gameplay {
                    emit(if i == 0 { SELECT } else { NEXT });
                    handled[i].store(true, SeqCst);
                } else if now - b.pressed >= 700_000 {
                    emit(if i == 0 { PREVIOUS } else { BACK });
                    handled[i].store(true, SeqCst);
                }
            }
            self.board[i] = b;
        }
        if !down[0] && !down[1] && !self.board[0].stable && !self.board[1].stable {
            self.chord = false;
        }
    }
}

#[cfg(test)]
mod tests {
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
