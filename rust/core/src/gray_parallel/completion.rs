use super::{History, Job, ResultRow, delivered_level, gray_routes, ptr};
use super::pulses::row_idle;

#[inline]
unsafe fn pulse_directions(job: &Job, byte: usize) -> (u32, u32) {
    // SAFETY: Completion supplies both input masks with a readable byte at this worker’s row offset.
    let (b, w) = unsafe {
        (
            u32::from(*job.black_in.add(byte)),
            u32::from(*job.white_in.add(byte)),
        )
    };
    let fb = if job.follow_black_in.is_null() {
        0
    } else {
        // SAFETY: The optional black follow-up mask is present and uses the primary mask dimensions.
        u32::from(unsafe { *job.follow_black_in.add(byte) })
    };
    let fw = if job.follow_white_in.is_null() {
        0
    } else {
        // SAFETY: The optional white follow-up mask covers the same row and byte as the primary mask.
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
        // SAFETY: The caller selects byte from the current row and retains the masks until completion.
        let (requested, directions) = unsafe { pulse_directions(job, byte) };
        let mut remaining_active = before;
        let mut bits = requested & u32::from(before);
        while bits != 0 {
            let shift = bits.trailing_zeros() as usize;
            let i = byte * 8 + 7 - shift;
            bits &= bits - 1;
            // SAFETY: Intersecting with the active byte limits shift to 0..8 and i to this group of pixels.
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
            // SAFETY: Only this worker updates the selected pixel and its earlier read copied the value.
            unsafe {
                pixels
                    .add(i)
                    .write((state & 0xf000) | (((remaining - delivered) << 8 | next) as u16));
            }
            if (counted >> shade) & 1 != 0 {
                // SAFETY: A nonzero counted bit requires a live history plane with one entry per owned pixel.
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
    // SAFETY: The worker reads immutable routing and derives pointers into disjoint plan rows.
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
        // SAFETY: The range supplied by the scheduler lies inside the 200-row active mask.
        if unsafe { row_idle(active, y) } {
            continue;
        }
        for byte in y * 25..y * 25 + 25 {
            // SAFETY: Each loop iteration visits one of the 25 bytes in this exclusively owned row.
            let before = unsafe { *active.add(byte) };
            // SAFETY: The worker owns the associated eight pixels and any history entries through apply.
            let remaining_active = unsafe { delivery.apply(byte, before, job, result) };
            if remaining_active != before {
                // SAFETY: No other worker accesses this assigned active byte until completion is joined.
                unsafe {
                    active.add(byte).write(remaining_active);
                }
            }
        }
    }
}
