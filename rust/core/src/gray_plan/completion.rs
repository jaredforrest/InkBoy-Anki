//! Account for pulses actually delivered by the display.
use super::{
    BYTES, History, Plan, delivered_level, gray_routes, level, pack, remaining, source, target,
};
use core::ptr;

// A simultaneous black and white pulse delivers no net step.
fn directed_step(distance: i32, black: u8, white: u8) -> usize {
    usize::from(if distance > 0 {
        white != 0 && black == 0
    } else {
        distance < 0 && black != 0 && white == 0
    })
}

fn record_steps(history: &mut History, distance: i32, delivered: usize) {
    let counter = if distance < 0 {
        &mut history.black_steps
    } else {
        &mut history.white_steps
    };
    *counter = counter.saturating_add(delivered as u8);
}

unsafe fn complete(
    p: &mut Plan,
    black: *const u8,
    white: *const u8,
    follow_black: *const u8,
    follow_white: *const u8,
) {
    // SAFETY: primary masks are initialized arrays. Each optional pointer is
    // either null or a full additional mask. None overlaps the mutable plan or history.
    let (black, white, follow_black, follow_white) = unsafe {
        (
            &*black.cast::<[u8; BYTES]>(),
            &*white.cast::<[u8; BYTES]>(),
            follow_black.cast::<[u8; BYTES]>().as_ref(),
            follow_white.cast::<[u8; BYTES]>().as_ref(),
        )
    };
    let mut pending = p.pending;
    let gray = p.adaptive_configured && gray_routes(&p.adaptive);
    for byte in 0..BYTES {
        let (black, white) = (black[byte], white[byte]);
        let fb = follow_black.map_or(0, |mask| mask[byte]);
        let fw = follow_white.map_or(0, |mask| mask[byte]);
        let mut active = p.active[byte];
        let mut bits = (black | white | fb | fw) & active;
        while bits != 0 {
            let shift = bits.trailing_zeros() as usize;
            let bit = 1u8 << shift;
            let i = byte * 8 + 7 - shift;
            let pixel = p.pixel[i];
            let shade = target(pixel);
            let l = level(pixel);
            let distance = (shade * 64) as i32 - l as i32;
            let old_remaining = remaining(pixel);
            let steps = directed_step(distance, black & bit, white & bit)
                + directed_step(distance, fb & bit, fw & bit);
            let delivered = steps.min(old_remaining);
            if delivered != 0 {
                let new_level = delivered_level(shade, l, old_remaining, delivered);
                let remaining = old_remaining - delivered;
                if remaining == 0 {
                    active &= !bit;
                    pending -= 1;
                }
                p.pixel[i] = pack(new_level, remaining, shade, source(pixel));
                if !p.history.is_null() && (shade == 0 || shade == 3 || gray) {
                    // SAFETY: the caller provides one writable history per pixel.
                    let history = unsafe { &mut *p.history.add(i) };
                    record_steps(history, distance, delivered);
                }
            }
            bits &= !bit;
        }
        p.active[byte] = active;
    }
    p.pending = pending;
}
/// # Safety
/// p is an initialized, uniquely borrowed plan; black and white are readable 5000-byte masks of delivered pulses.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_complete(p: *mut Plan, black: *const u8, white: *const u8) {
    // SAFETY: the caller gives exclusive access to the plan and its history,
    // with two readable masks. Null follow-up masks contribute no steps.
    unsafe {
        complete(&mut *p, black, white, ptr::null(), ptr::null());
    }
}
/// # Safety
/// p is an initialized, uniquely borrowed plan; black and white are readable 5000-byte masks; fb and fw
/// are null or readable masks of that size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_complete_pair(
    p: *mut Plan,
    black: *const u8,
    white: *const u8,
    fb: *const u8,
    fw: *const u8,
) {
    // SAFETY: both mask pairs remain readable during this exclusive completion,
    // except optional follow-up pointers that complete treats as absent.
    unsafe {
        complete(&mut *p, black, white, fb, fw);
    }
}
