use super::{Job, ptr};

pub(super) unsafe fn row_idle(active: *const u8, row: usize) -> bool {
    // SAFETY: The scheduler restricts row to the 200 rows of a 25-byte-per-row active plane.
    let from = unsafe { active.add(row * 25) };
    // SAFETY: Byte 24 is the final byte of the selected row.
    let mut any = u32::from(unsafe { *from.add(24) });
    for i in 0..6 {
        // SAFETY: Six unaligned words span exactly the first 24 bytes of the row.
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
        // SAFETY: A nonzero byte has shift below eight, selecting one of its eight associated pixels.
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
    // SAFETY: The mask job retains its initialized plan throughout the worker read.
    let active = unsafe { ptr::addr_of!((*job.plan).active).cast::<u8>() };
    // SAFETY: The pixel plane belongs to that same live plan. No whole-plan borrow crosses workers.
    let pixels = unsafe { ptr::addr_of!((*job.plan).pixel).cast::<u16>() };
    let length = (end - begin) * 25;
    // SAFETY: Each output contains 25 bytes per row and this worker exclusively owns begin..end.
    unsafe {
        ptr::write_bytes(job.black_out.add(begin * 25), 0, length);
        ptr::write_bytes(job.white_out.add(begin * 25), 0, length);
    }
    let follow = !job.follow_black_out.is_null();
    if follow {
        // SAFETY: Paired preparation supplies both follow-up outputs with the same disjoint row assignment.
        unsafe {
            ptr::write_bytes(job.follow_black_out.add(begin * 25), 0, length);
            ptr::write_bytes(job.follow_white_out.add(begin * 25), 0, length);
        }
    }
    let hold = if follow { job.hold_mask } else { 0xffff };
    let mut count = 0;
    for y in begin..end {
        // SAFETY: The assigned row lies inside the active plane retained by this job.
        if unsafe { row_idle(active, y) } {
            continue;
        }
        for byte in y * 25..y * 25 + 25 {
            // SAFETY: The inner loop visits exactly the 25 active bytes of row y.
            let bits = unsafe { *active.add(byte) };
            count += bits.count_ones();
            // SAFETY: Each active byte maps to eight initialized pixels within the same row.
            let (b, w, fb, fw) = unsafe { mask_byte(bits, pixels, byte, hold) };
            // SAFETY: This byte belongs to the cleared output rows. Follow-up pointers are paired when enabled.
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
