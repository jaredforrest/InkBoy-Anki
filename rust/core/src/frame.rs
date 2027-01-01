//! Shared packed-frame orientation and single-producer/single-consumer buffer.
use core::{
    ptr,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};
pub const PACKED_BYTES: usize = 160 * 144 / 4;
static ROTATED: AtomicBool = AtomicBool::new(false);

const fn reversed_table() -> [u8; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let b = i as u8;
        table[i] = ((b & 3) << 6) | ((b & 12) << 2) | ((b >> 2) & 12) | (b >> 6);
        i += 1;
    }
    table
}
static REVERSED: [u8; 256] = reversed_table();

#[unsafe(no_mangle)]
pub extern "C" fn orientation_set(rotated: bool) {
    ROTATED.store(rotated, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
pub extern "C" fn orientation_rotated() -> bool {
    ROTATED.load(Ordering::Relaxed)
}

/// # Safety
/// Source and destination must be valid for one complete packed frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn orientation_rotate_packed(dst: *mut u8, src: *const u8) {
    for i in 0..PACKED_BYTES {
        // SAFETY: The reversed index stays inside the full source frame for every i below PACKED_BYTES.
        let byte = unsafe { *src.add(PACKED_BYTES - 1 - i) };
        // SAFETY: The separate output frame has PACKED_BYTES writable slots and the table covers every byte.
        unsafe { dst.add(i).write(REVERSED[usize::from(byte)]) };
    }
}

const DIRTY: u32 = 4;
const INDEX: u32 = 3;

#[repr(C)]
pub struct LatestFrame {
    pixels: [[u8; PACKED_BYTES]; 3],
    middle: AtomicU32,
    front: u32,
    back: u32,
}
crate::target_abi::layout!(LatestFrame, LATEST_FRAME_T_SIZE, LATEST_FRAME_T_ALIGN,
    pixels => LATEST_FRAME_T_pixels,
    middle => LATEST_FRAME_T_middle,
    front => LATEST_FRAME_T_front,
    back => LATEST_FRAME_T_back,
);

// Raw field access is deliberate: producer and consumer own different slots,
// so creating an exclusive reference to the complete shared struct would be
// invalid while the other task has a view of its current buffer.
unsafe fn pixels(frame: *mut LatestFrame, index: u32) -> *mut u8 {
    // SAFETY: Only indices zero through two circulate among the three initialized frame slots.
    unsafe {
        ptr::addr_of_mut!((*frame).pixels)
            .cast::<u8>()
            .add(index as usize * PACKED_BYTES)
    }
}

/// # Safety
/// Frame and source must be valid and disjoint. Both tasks must be stopped or excluded.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn latest_frame_seed(frame: *mut LatestFrame, source: *const u8) {
    // SAFETY: Both tasks are excluded and the source is separate from the three writable destinations.
    unsafe {
        for index in 0..3 {
            ptr::copy_nonoverlapping(source, pixels(frame, index), PACKED_BYTES);
        }
        ptr::addr_of_mut!((*frame).front).write(0);
        ptr::addr_of_mut!((*frame).back).write(2);
        ptr::addr_of_mut!((*frame).middle).write(AtomicU32::new(1));
    }
}

/// # Safety
/// Only the producer may call this function. Source must hold one frame disjoint from back.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn latest_frame_publish(frame: *mut LatestFrame, source: *const u8) {
    // SAFETY: The producer exclusively owns back until its release swap acquires the former middle slot.
    unsafe {
        let back = ptr::addr_of_mut!((*frame).back);
        let index = back.read();
        ptr::copy_nonoverlapping(source, pixels(frame, index), PACKED_BYTES);
        let middle = &*ptr::addr_of!((*frame).middle);
        back.write(middle.swap(index | DIRTY, Ordering::AcqRel) & INDEX);
    }
}

/// # Safety
/// Only the consumer may call this function. The returned pointer remains
/// readable until the next acquire or seed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn latest_frame_acquire(frame: *mut LatestFrame) -> *const u8 {
    // SAFETY: Only the consumer changes front. The acquire swap makes the published pixels visible.
    unsafe {
        let front = ptr::addr_of_mut!((*frame).front);
        let middle = &*ptr::addr_of!((*frame).middle);
        if middle.load(Ordering::Acquire) & DIRTY != 0 {
            front.write(middle.swap(front.read(), Ordering::AcqRel) & INDEX);
        }
        pixels(frame, front.read())
    }
}

/// # Safety
/// Only the consumer may call this. The writable destination frame must be separate from the shared slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn latest_frame_copy(frame: *mut LatestFrame, destination: *mut u8) {
    // SAFETY: The consumer retains the acquired slot through this copy into a separate full-size output.
    unsafe { ptr::copy_nonoverlapping(latest_frame_acquire(frame), destination, PACKED_BYTES) };
}
