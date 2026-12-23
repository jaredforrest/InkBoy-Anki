//! Level-button debounce, hold and chord recognition in the input watcher.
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
static mut BOARD: [Button; 2] = [BUTTON; 2];
static mut WIRED: Pad = PAD;
static HANDLED: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];
static mut CHORD: bool = false;
static mut CHORD_REPORTED: bool = false;
static mut CHORD_STARTED: i64 = 0;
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
    unsafe {
        WIRED = PAD;
        for i in 0..2 {
            let down = inkboy_input_button_down(i as u32);
            BOARD[i] = Button {
                raw: down,
                stable: down,
                changed: 0,
                pressed: 0,
            };
            HANDLED[i].store(true, SeqCst);
        }
        QUIET.store(!BOARD[0].raw && !BOARD[1].raw, SeqCst);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_input_button_raw(index: u32) -> bool {
    unsafe { BOARD[index as usize].raw }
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
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_input_sampling_needed() -> bool {
    unsafe {
        if WIRED.raw != WIRED.stable || (WIRED.fault && inkboy_input_wired_int_low()) {
            return true;
        }
        for i in 0..2 {
            let b = BOARD[i];
            if b.raw != b.stable || (b.stable && !HANDLED[i].load(SeqCst)) {
                return true;
            }
        }
        BOARD[0].raw && BOARD[1].raw && !CHORD_REPORTED
    }
}
fn sample_pad(now: i64) {
    unsafe {
        if !wired_pad_active() {
            return;
        }
        let mut raw = 0;
        if wired_pad_read(&mut raw) != 0 {
            if WIRED.fault {
                return;
            }
            inkboy_input_log_wired_failure();
            WIRED.fault = true;
            WIRED.raw = 0;
            WIRED.stable = 0;
            wired_pad_publish(0);
            input_notify();
            return;
        }
        WIRED.fault = false;
        if raw != WIRED.raw {
            WIRED.raw = raw;
            WIRED.changed = now;
        }
        if now - WIRED.changed >= 8000 && WIRED.stable != raw {
            WIRED.stable = raw;
            wired_pad_publish(raw);
            input_notify();
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn input_sample_hardware() {
    unsafe {
        let now = esp_timer_get_time();
        sample_pad(now);
        let down = [inkboy_input_button_down(0), inkboy_input_button_down(1)];
        if down[0] && down[1] {
            if !CHORD {
                if inkboy_input_gameplay() {
                    inkboy_input_enqueue(BACK);
                }
                CHORD = true;
                CHORD_REPORTED = false;
            }
            if CHORD_STARTED == 0 {
                CHORD_STARTED = now;
            }
            if !CHORD_REPORTED && now - CHORD_STARTED >= 2_000_000 {
                inkboy_input_enqueue(PC);
                CHORD_REPORTED = true;
            }
        } else {
            CHORD_STARTED = 0;
        }
        for i in 0..2 {
            let mut b = BOARD[i];
            let raw = down[i];
            if raw != b.raw {
                b.raw = raw;
                b.changed = now;
            }
            if now - b.changed >= 30_000 && b.stable != raw {
                b.stable = raw;
                if raw {
                    b.pressed = now;
                    HANDLED[i].store(CHORD, SeqCst);
                } else if !HANDLED[i].load(SeqCst) {
                    inkboy_input_enqueue(if i == 0 { SELECT } else { NEXT });
                    HANDLED[i].store(true, SeqCst);
                }
            }
            if CHORD {
                HANDLED[i].store(true, SeqCst);
            }
            if b.stable && !HANDLED[i].load(SeqCst) {
                if inkboy_input_gameplay() {
                    inkboy_input_enqueue(if i == 0 { SELECT } else { NEXT });
                    HANDLED[i].store(true, SeqCst);
                } else if now - b.pressed >= 700_000 {
                    inkboy_input_enqueue(if i == 0 { PREVIOUS } else { BACK });
                    HANDLED[i].store(true, SeqCst);
                }
            }
            BOARD[i] = b;
        }
        if !down[0] && !down[1] && !BOARD[0].stable && !BOARD[1].stable {
            CHORD = false;
        }
        QUIET.store(
            !down[0] && !down[1] && WIRED.stable == 0 && !inkboy_input_sampling_needed(),
            SeqCst,
        );
    }
}
