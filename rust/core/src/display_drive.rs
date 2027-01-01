//! Bit-plane counters for pending black and white e-paper pulses.
use core::ptr;
const WORDS: usize = 1250;
type Plane = [u32; WORDS];
#[repr(C)]
pub struct DriveCounters {
    target: Plane,
    count: [Plane; 4],
    pub pending_pixels: u32,
}
crate::target_abi::layout!(DriveCounters, DRIVE_COUNTERS_T_SIZE, DRIVE_COUNTERS_T_ALIGN,
    target => DRIVE_COUNTERS_T_target,
    count => DRIVE_COUNTERS_T_count,
    pending_pixels => DRIVE_COUNTERS_T_pending_pixels,
);
/// # Safety
/// c is writable and clean points to a distinct 5000-byte frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drive_counters_seed(c: *mut DriveCounters, clean: *const u8) {
    // SAFETY: The caller provides a complete clean frame and writable independent counter storage.
    unsafe {
        ptr::copy_nonoverlapping(clean, ptr::addr_of_mut!((*c).target).cast(), WORDS * 4);
        ptr::write_bytes(ptr::addr_of_mut!((*c).count), 0, 1);
        (*c).pending_pixels = 0;
    }
}
#[derive(Clone, Copy)]
pub struct PulseBudget {
    pub black: u32,
    pub white: u32,
}
/// # Safety
/// c is initialized and uniquely borrowed; target has 5000 readable bytes; black and white are distinct
/// writable 5000-byte masks.
pub unsafe fn drive_counters_prepare(
    c: *mut DriveCounters,
    target: *const u8,
    pulses: PulseBudget,
    black: *mut u8,
    white: *mut u8,
) -> u32 {
    // SAFETY: The caller retains exclusive access to initialized counters through mask preparation.
    let c = unsafe { &mut *c };
    let mut pending = 0;
    for i in 0..WORDS {
        // SAFETY: WORDS bounds four-byte reads within the target frame and alignment is not assumed.
        let next = unsafe { target.cast::<u32>().add(i).read_unaligned() };
        let changed = next ^ c.target[i];
        let mut active = 0;
        for plane in 0..4 {
            let mut value = c.count[plane][i];
            if changed != 0 {
                let budget = (if pulses.black & (1 << plane) != 0 {
                    !next
                } else {
                    0
                }) | (if pulses.white & (1 << plane) != 0 {
                    next
                } else {
                    0
                });
                value = (value & !changed) | (budget & changed);
                c.count[plane][i] = value;
            }
            active |= value;
        }
        c.target[i] = next;
        // SAFETY: The distinct output masks each hold WORDS unaligned words and i is below that bound.
        unsafe {
            black.cast::<u32>().add(i).write_unaligned(active & !next);
            white.cast::<u32>().add(i).write_unaligned(active & next);
        }
        pending += active.count_ones();
    }
    c.pending_pixels = pending;
    pending
}
/// # Safety
/// c is initialized and uniquely borrowed; black and white are readable 5000-byte masks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drive_counters_complete(
    c: *mut DriveCounters,
    black: *const u8,
    white: *const u8,
) {
    // SAFETY: The display owner provides exclusive initialized counters separate from both delivered masks.
    let c = unsafe { &mut *c };
    let mut pending = 0;
    for i in 0..WORDS {
        // SAFETY: The black mask supplies four readable bytes for each of WORDS entries.
        let b = unsafe { black.cast::<u32>().add(i).read_unaligned() };
        // SAFETY: The white mask has the same frame size and permits unaligned reads.
        let w = unsafe { white.cast::<u32>().add(i).read_unaligned() };
        let active = c.count.iter().fold(0, |active, plane| active | plane[i]);
        let mut borrow = active & ((b & !c.target[i]) | (w & c.target[i]));
        let mut remaining = 0;
        for plane in &mut c.count {
            let old = plane[i];
            plane[i] = old ^ borrow;
            borrow &= !old;
            remaining |= plane[i];
        }
        pending += remaining.count_ones();
    }
    c.pending_pixels = pending;
}
