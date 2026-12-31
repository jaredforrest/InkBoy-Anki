//! Adjust the launched and released recovery masks for custom grayscale doses.
use crate::{gray_plan::Plan, viewport::CLASSIC};
#[repr(C)]
pub struct Doses {
    pub launched: *const u8,
    pub released: *const u8,
    pub returning: [*const u8; 2],
    pub black: u8,
    pub light_halves: u8,
    pub dark_halves: u8,
}
crate::target_abi::layout!(Doses, GRAY_DOSES_T_SIZE, GRAY_DOSES_T_ALIGN,
    launched => GRAY_DOSES_T_launched,
    released => GRAY_DOSES_T_released,
    returning => GRAY_DOSES_T_returning,
    black => GRAY_DOSES_T_black,
    light_halves => GRAY_DOSES_T_light_halves,
    dark_halves => GRAY_DOSES_T_dark_halves,
);
#[repr(C)]
pub struct Scans {
    pub black: *mut u8,
    pub white: *mut u8,
    pub follow_black: *mut u8,
    pub follow_white: *mut u8,
}
crate::target_abi::layout!(Scans, GRAY_SCANS_T_SIZE, GRAY_SCANS_T_ALIGN,
    black => GRAY_SCANS_T_black,
    white => GRAY_SCANS_T_white,
    follow_black => GRAY_SCANS_T_follow_black,
    follow_white => GRAY_SCANS_T_follow_white,
);
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Launch,
    Release,
    Return,
}
unsafe fn adjust_pixel(p: &mut Plan, i: usize, d: &Doses, step: Step, s: &Scans) {
    let pixel = &mut p.pixel[i];
    let mut remaining = (*pixel >> 8) & 15;
    let target = (*pixel >> 12) & 3;
    if remaining == 0 {
        return;
    }
    let byte = i / 8;
    let bit = 128u8 >> (i % 8);
    if step == Step::Launch {
        if target == 0 {
            remaining = u16::from(d.black);
            *pixel = (*pixel & !0x0f00) | (remaining << 8);
            unsafe {
                if remaining > 1 {
                    *s.follow_black.add(byte) |= bit;
                } else {
                    *s.follow_black.add(byte) &= !bit;
                }
            }
        }
        return;
    }
    if target != 1 && target != 2 {
        return;
    }
    let halves = if target == 2 {
        d.light_halves
    } else {
        d.dark_halves
    };
    if step == Step::Release {
        remaining = u16::from(halves / 2);
        *pixel = (*pixel & !0x0f00) | (remaining << 8);
    }
    if step == Step::Release || halves & 1 != 0 {
        if halves & 1 != 0 && remaining == 1 {
            unsafe {
                *s.black.add(byte) |= bit;
                *s.white.add(byte) &= !bit;
                *s.follow_black.add(byte) &= !bit;
                *s.follow_white.add(byte) |= bit;
            }
        } else if halves & 1 != 0 || remaining == 1 {
            unsafe {
                *s.follow_white.add(byte) &= !bit;
            }
        }
    }
}
fn fill_first(source: usize) -> usize {
    (source * 5).div_ceil(4)
}
unsafe fn mask(p: &mut Plan, mask: *const u8, d: &Doses, step: Step, s: &Scans) {
    let view = if p.view.width == 0 { CLASSIC } else { p.view };
    let fill = view.width != 160;
    for byte in 0..40 * 144 {
        let mut bits = unsafe { *mask.add(byte) };
        while bits != 0 {
            let x = byte % 40 * 4 + bits.trailing_zeros() as usize / 2;
            let y = byte / 40;
            let (x0, x1, y0, y1) = if fill {
                (
                    fill_first(x),
                    fill_first(x + 1),
                    fill_first(y),
                    fill_first(y + 1),
                )
            } else {
                (x, x + 1, y, y + 1)
            };
            for py in y0..y1 {
                for px in x0..x1 {
                    unsafe {
                        adjust_pixel(
                            p,
                            (view.y as usize + py) * 200 + view.x as usize + px,
                            d,
                            step,
                            s,
                        );
                    }
                }
            }
            bits &= bits - 1;
        }
    }
}
/// # Safety
/// p is an initialized, uniquely borrowed plan; d and s are valid configurations whose mask pointers are
/// null where permitted or reference their required readable frames.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_doses_apply(p: *mut Plan, d: *const Doses, s: *const Scans) {
    let (p, d, s) = unsafe { (&mut *p, &*d, &*s) };
    let view = if p.view.width == 0 { CLASSIC } else { p.view };
    if !matches!((view.width, view.height), (160, 144) | (200, 180)) {
        return;
    }
    if !d.launched.is_null() {
        unsafe {
            mask(p, d.launched, d, Step::Launch, s);
        }
    }
    if !d.released.is_null() {
        unsafe {
            mask(p, d.released, d, Step::Release, s);
        }
    }
    let count = if d.light_halves & 1 != 0 {
        (d.light_halves / 2).saturating_sub(1)
    } else {
        0
    };
    for k in 0..usize::from(count).min(d.returning.len()) {
        if !d.returning[k].is_null() {
            unsafe {
                mask(p, d.returning[k], d, Step::Return, s);
            }
        }
    }
}
