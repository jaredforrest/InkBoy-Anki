use super::{History, Job, ResultRow, delivered_level, gray_routes, ptr};

unsafe fn row_idle(active: *const u8, row: usize) -> bool {
    let from = unsafe { active.add(row * 25) };
    let mut any = u32::from(unsafe { *from.add(24) });
    for i in 0..6 {
        any |= unsafe { from.cast::<u32>().add(i).read_unaligned() };
    }
    any == 0
}

#[inline]
unsafe fn mask_byte(mut bits: u8, pixels: *const u16, byte: usize, hold: u32) -> (u8, u8, u8, u8) {
    let (mut b, mut w, mut fb, mut fw) = (0, 0, 0, 0);
    while bits != 0 {
        let shift = bits.trailing_zeros() as usize;
        let bit = 1u8 << shift;
        let state = unsafe { *pixels.add(byte * 8 + 7 - shift) };
        let lighten = (state >> 6) & 0xc0 > state & 255;
        let next = state & 0xf00 > 0x100 && (hold >> (state >> 12)) & 1 == 0;
        if lighten {
            w |= bit;
            if next {
                fw |= bit;
            }
        } else {
            b |= bit;
            if next {
                fb |= bit;
            }
        }
        bits &= bits - 1;
    }
    (b, w, fb, fw)
}

pub(super) unsafe fn mask_range(job: &Job, begin: usize, end: usize) -> u32 {
    let active = unsafe { ptr::addr_of!((*job.plan).active).cast::<u8>() };
    let pixels = unsafe { ptr::addr_of!((*job.plan).pixel).cast::<u16>() };
    let length = (end - begin) * 25;
    unsafe {
        ptr::write_bytes(job.black_out.add(begin * 25), 0, length);
        ptr::write_bytes(job.white_out.add(begin * 25), 0, length);
    }
    let follow = !job.follow_black_out.is_null();
    if follow {
        unsafe {
            ptr::write_bytes(job.follow_black_out.add(begin * 25), 0, length);
            ptr::write_bytes(job.follow_white_out.add(begin * 25), 0, length);
        }
    }
    let hold = if follow { job.hold_mask } else { 0xffff };
    let mut count = 0;
    for y in begin..end {
        if unsafe { row_idle(active, y) } {
            continue;
        }
        for byte in y * 25..y * 25 + 25 {
            let bits = unsafe { *active.add(byte) };
            count += bits.count_ones();
            let (b, w, fb, fw) = unsafe { mask_byte(bits, pixels, byte, hold) };
            unsafe {
                job.black_out.add(byte).write(b);
                job.white_out.add(byte).write(w);
                if follow {
                    job.follow_black_out.add(byte).write(fb);
                    job.follow_white_out.add(byte).write(fw);
                }
            }
        }
    }
    count
}

#[inline]
unsafe fn pulse_directions(job: &Job, byte: usize) -> (u32, u32) {
    let (b, w) = unsafe {
        (
            u32::from(*job.black_in.add(byte)),
            u32::from(*job.white_in.add(byte)),
        )
    };
    let fb = if job.follow_black_in.is_null() {
        0
    } else {
        u32::from(unsafe { *job.follow_black_in.add(byte) })
    };
    let fw = if job.follow_white_in.is_null() {
        0
    } else {
        u32::from(unsafe { *job.follow_white_in.add(byte) })
    };
    let directions = (w & !b) | ((b & !w) << 8) | ((fw & !fb) << 16) | ((fb & !fw) << 24);
    (b | w | fb | fw, directions)
}

struct Delivery {
    history: *mut History,
    pixels: *mut u16,
    counted: u32,
}

impl Delivery {
    #[inline]
    unsafe fn apply(&self, byte: usize, before: u8, job: &Job, result: &mut ResultRow) -> u8 {
        let Self {
            history,
            pixels,
            counted,
        } = *self;
        let (requested, directions) = unsafe { pulse_directions(job, byte) };
        let mut remaining_active = before;
        let mut bits = requested & u32::from(before);
        while bits != 0 {
            let shift = bits.trailing_zeros() as usize;
            let i = byte * 8 + 7 - shift;
            bits &= bits - 1;
            let state = unsafe { *pixels.add(i) };
            let shade = usize::from((state >> 12) & 3);
            let level = usize::from(state & 255);
            let goal = shade * 64;
            let remaining = usize::from((state >> 8) & 15);
            if level == goal {
                continue;
            }
            let darken = usize::from(level > goal);
            let selected = directions >> (shift + 8 * darken);
            let steps = ((selected & 1) + ((selected >> 16) & 1)) as usize;
            let delivered = steps.min(remaining);
            if delivered == 0 {
                continue;
            }
            let next = delivered_level(shade, level, remaining, delivered);
            if remaining == delivered {
                remaining_active &= !(1 << shift);
                result.pending_delta -= 1;
            }
            unsafe {
                pixels
                    .add(i)
                    .write((state & 0xf000) | (((remaining - delivered) << 8 | next) as u16));
            }
            if (counted >> shade) & 1 != 0 {
                let h = unsafe { &mut *history.add(i) };
                let counter = if darken != 0 {
                    &mut h.black_steps
                } else {
                    &mut h.white_steps
                };
                *counter = counter.saturating_add(delivered as u8);
            }
        }
        remaining_active
    }
}

pub(super) unsafe fn complete_range(job: &Job, begin: usize, end: usize, result: &mut ResultRow) {
    let p = job.plan;
    let (history, pixels, active, gray) = unsafe {
        (
            (*p).history,
            ptr::addr_of_mut!((*p).pixel).cast::<u16>(),
            ptr::addr_of_mut!((*p).active).cast::<u8>(),
            (*p).adaptive_configured && gray_routes(&(*p).adaptive),
        )
    };
    let counted = if history.is_null() {
        0
    } else if gray {
        15
    } else {
        9
    };
    let delivery = Delivery {
        history,
        pixels,
        counted,
    };
    for y in begin..end {
        if unsafe { row_idle(active, y) } {
            continue;
        }
        for byte in y * 25..y * 25 + 25 {
            let before = unsafe { *active.add(byte) };
            let remaining_active = unsafe { delivery.apply(byte, before, job, result) };
            if remaining_active != before {
                unsafe {
                    active.add(byte).write(remaining_active);
                }
            }
        }
    }
}
