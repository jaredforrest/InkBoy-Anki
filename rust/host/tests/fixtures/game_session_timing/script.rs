//! Deterministic input, one-byte panel motion, and sample interval tracking.
use super::*;
const PERIOD: i64 = 33334;
#[derive(Default, Clone, Copy)]
pub(super) struct Script {
    pub origin: i64,
    epoch: i64,
    time: i64,
    last_bucket: i64,
    pub samples: u32,
    pub scenario: u32,
    manual: bool,
    manual_seen: bool,
    pub steady: u32,
    pub longest: i64,
    pub shortest: i64,
}
static mut SCRIPT: Script = unsafe { std::mem::zeroed() };
pub(super) fn read() -> Script {
    unsafe { SCRIPT }
}
pub(super) fn reset(scenario: u32) {
    unsafe {
        SCRIPT = Script {
            scenario,
            ..Script::default()
        }
    }
}
pub(super) extern "C" fn boot() -> u32 {
    unsafe {
        let t = host_clock_us - SCRIPT.origin;
        if SCRIPT.scenario == 1 && !SCRIPT.manual_seen && t >= 120000 {
            SCRIPT.manual_seen = true;
            SCRIPT.manual = true;
            return 1;
        }
        let limit = match SCRIPT.scenario {
            5 => 260_000_000,
            6 => 300_000_000,
            _ => 2_500_000,
        };
        if t >= limit { 2 } else { 0 }
    }
}
pub(super) extern "C" fn connected() -> bool {
    unsafe { !(SCRIPT.scenario == 3 && host_clock_us - SCRIPT.origin >= 300000) }
}
pub(super) extern "C" fn full(_: *const u8) {
    unsafe {
        SCRIPT.manual = false;
        SCRIPT.epoch = host_clock_us;
        SCRIPT.last_bucket = -1;
        if host_panel.fulls == 1 {
            SCRIPT.origin = host_clock_us
        }
    }
}
pub(super) unsafe extern "C" fn before(black: *const u8, white: *const u8) {
    for i in 1..5000 {
        unsafe { assert_eq!(black.add(i).read() | white.add(i).read(), 0) }
    }
}

fn sample(now: i64) {
    unsafe {
        let bucket = (now - SCRIPT.epoch) / PERIOD;
        assert!(bucket > SCRIPT.last_bucket);
        SCRIPT.last_bucket = bucket;
        if SCRIPT.scenario == 4 && SCRIPT.samples != 0 && SCRIPT.time - SCRIPT.origin >= 500000 {
            let gap = now - SCRIPT.time;
            if SCRIPT.steady == 0 || gap > SCRIPT.longest {
                SCRIPT.longest = gap
            }
            if SCRIPT.steady == 0 || gap < SCRIPT.shortest {
                SCRIPT.shortest = gap
            }
            SCRIPT.steady += 1;
        }
        SCRIPT.time = now;
        SCRIPT.samples += 1;
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gb_video_convert_fast(_: *mut u8, _: *const u8, panel: *mut u8) -> u32 {
    unsafe {
        let now = host_clock_us;
        if !paused() && !SCRIPT.manual {
            sample(now)
        }
        let t = now - SCRIPT.origin;
        let next = if paused() {
            255
        } else if SCRIPT.scenario >= 4 {
            !(0x80u8 >> ((t / 50000) % 8))
        } else if t < 400000 {
            !(0x80u8 >> ((t / 100000) % 4))
        } else if t < 1800000 {
            255
        } else {
            127
        };
        u32::from(panel.replace(next) != next)
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gb_video_prepare_gray(
    video: *mut u8,
    packed: *const u8,
    panel: *mut u8,
) -> u32 {
    unsafe { gb_video_convert_fast(video, packed, panel) }
}
