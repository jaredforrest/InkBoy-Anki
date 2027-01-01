//! Compute pulse masks without reading uninitialized display buffers.
use super::{BYTES, Plan, gray_plan_target, level, remaining, source, target};
use core::mem::MaybeUninit;

type Mask = [MaybeUninit<u8>; BYTES];
struct Output<'a> {
    black: &'a mut Mask,
    white: &'a mut Mask,
}

impl Output<'_> {
    fn write(&mut self, byte: usize, black: u8, white: u8) {
        self.black[byte].write(black);
        self.white[byte].write(white);
    }
}

fn masks(p: &Plan, mut first: Output<'_>, mut follow: Option<Output<'_>>, hold: u32) -> u32 {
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
            if follow.is_some()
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
        first.write(byte, b, w);
        if let Some(next) = &mut follow {
            next.write(byte, fb, fw);
        }
    }
    count
}
/// # Safety
/// p is an initialized plan; black and white each point to distinct writable 5000-byte masks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_masks(p: *const Plan, black: *mut u8, white: *mut u8) -> u32 {
    // SAFETY: the plan is shared only for reading. The two separate outputs each
    // hold BYTES bytes and may be uninitialized on entry.
    unsafe {
        let first = Output {
            black: &mut *black.cast(),
            white: &mut *white.cast(),
        };
        masks(&*p, first, None, 0xffff)
    }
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
    // SAFETY: exclusive retargeting ends before the mask pass borrows the plan.
    // The caller supplies a complete input frame and two distinct output masks.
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
    // SAFETY: no worker accesses this plan. Once retargeting consumes the inputs,
    // each supplied mask owns a disjoint BYTES-byte span, separate from the plan.
    unsafe {
        gray_plan_target(p, binary, game);
        let first = Output {
            black: &mut *black.cast(),
            white: &mut *white.cast(),
        };
        let follow = if fb.is_null() {
            None
        } else {
            Some(Output {
                black: &mut *fb.cast(),
                white: &mut *fw.cast(),
            })
        };
        masks(&*p, first, follow, hold)
    }
}
