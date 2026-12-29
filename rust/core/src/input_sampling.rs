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

mod buttons;
mod runtime;
