//! Prepare pulse masks and account for pulses actually delivered by the display.
use super::{
    BYTES, History, Plan, delivered_level, gray_plan_target, gray_routes, level, pack, remaining,
    source, target,
};
use core::ptr;

unsafe fn masks(
    p: &Plan,
    black: *mut u8,
    white: *mut u8,
    follow_black: *mut u8,
    follow_white: *mut u8,
    hold: u32,
) -> u32 {
    let mut count = 0;
    for byte in 0..BYTES {
        let mut bits = p.active[byte];
        let (mut b, mut w, mut fb, mut fw) = (0, 0, 0, 0);
        while bits != 0 {
            let shift = bits.trailing_zeros() as usize;
            let bit = 1u8 << shift;
            let pixel = p.pixel[byte * 8 + 7 - shift];
            let lighten = target(pixel) * 64 > level(pixel);
            if lighten {
                w |= bit;
            } else {
                b |= bit;
            }
            if !follow_black.is_null()
                && remaining(pixel) > 1
                && hold & (1 << (source(pixel) * 4 + target(pixel))) == 0
            {
                if lighten {
                    fw |= bit;
                } else {
                    fb |= bit;
                }
            }
            bits &= !bit;
            count += 1;
        }
        unsafe {
            black.add(byte).write(b);
            white.add(byte).write(w);
            if !follow_black.is_null() {
                follow_black.add(byte).write(fb);
                follow_white.add(byte).write(fw);
            }
        }
    }
    count
}
/// # Safety
/// p is an initialized plan; black and white each point to distinct writable 5000-byte masks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_masks(p: *const Plan, black: *mut u8, white: *mut u8) -> u32 {
    unsafe { masks(&*p, black, white, ptr::null_mut(), ptr::null_mut(), 0xffff) }
}
/// # Safety
/// p is an initialized, uniquely borrowed plan; binary has 5000 readable bytes, game is null or matches
/// the view, and black and white are distinct writable 5000-byte masks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_prepare(
    p: *mut Plan,
    binary: *const u8,
    game: *const u8,
    black: *mut u8,
    white: *mut u8,
) -> u32 {
    unsafe {
        gray_plan_target(p, binary, game);
        gray_plan_masks(p, black, white)
    }
}
/// # Safety
/// p is an initialized plan with no active worker; binary has 5000 readable bytes; game is null or
/// matches view; each output mask is independently writable for 5000 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_prepare_pair(
    p: *mut Plan,
    binary: *const u8,
    game: *const u8,
    black: *mut u8,
    white: *mut u8,
    fb: *mut u8,
    fw: *mut u8,
    hold: u32,
) -> u32 {
    unsafe {
        gray_plan_target(p, binary, game);
        masks(&*p, black, white, fb, fw, hold)
    }
}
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
    let mut pending = p.pending;
    let gray = p.adaptive_configured && gray_routes(&p.adaptive);
    for byte in 0..BYTES {
        let (black, white) = unsafe { (*black.add(byte), *white.add(byte)) };
        let fb = if follow_black.is_null() {
            0
        } else {
            unsafe { *follow_black.add(byte) }
        };
        let fw = if follow_white.is_null() {
            0
        } else {
            unsafe { *follow_white.add(byte) }
        };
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
    unsafe {
        complete(&mut *p, black, white, fb, fw);
    }
}
