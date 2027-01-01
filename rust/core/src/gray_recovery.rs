//! Regional ghost recovery for idle grayscale game content. The packed game
//! image remains emulator-owned; only the display's copy is modified.
use crate::{display_config::Recovery, gray_doses::Doses};
use core::{ffi::c_void, mem, ptr};

mod activity;
mod sweep;

const WORDS: usize = 1440;
const GROUP_BYTES: usize = 5760;
const ROWS: usize = 18;
const COLS: usize = 20;
const QUIET: usize = 6;
const EXPIRY: u32 = 30;
const RANKS: [u8; 64] = [
    59, 40, 2, 20, 43, 9, 45, 21, 32, 13, 55, 35, 56, 26, 0, 52, 7, 48, 28, 5, 16, 51, 38, 17, 44,
    23, 60, 42, 33, 8, 30, 63, 36, 1, 19, 12, 46, 58, 22, 11, 27, 57, 39, 54, 24, 3, 41, 53, 49,
    15, 31, 6, 37, 50, 18, 4, 10, 25, 47, 61, 14, 29, 62, 34,
];
type Words = [u32; WORDS];
// Packed frames may be byte aligned. A word is exactly four native-order bytes.
type Image = [[u8; 4]; WORDS];
const _: () = assert!(size_of::<Image>() == GROUP_BYTES);
#[derive(Default)]
struct Regions {
    trail: [u32; ROWS],
    pending: [u32; ROWS],
    active: [u32; ROWS],
    recent: [[u32; ROWS]; QUIET],
    born: [[u32; COLS]; ROWS],
    pan_quiet: u8,
    after_pan: bool,
}
struct Groups {
    previous: Words,
    anchor: Words,
    dirty: Words,
    masks: [Words; 16],
    black: [Words; 4],
    groups: usize,
    phase: usize,
    slot: u32,
    quiet: usize,
    broad: u32,
    tail: u32,
    burst_start: u32,
    passes: u32,
    starts: u32,
    scenes: u32,
    pending: bool,
    sweeping: bool,
    from_black: bool,
    releasing: bool,
    returning: [bool; 2],
    expire_paths: bool,
    small_tiles: bool,
    one_pass: bool,
    black_samples: u32,
    black_frames: u32,
    regions: Regions,
}
pub struct GrayRecovery {
    groups: Groups,
    tuning: Recovery,
}
unsafe extern "C" {
    fn heap_caps_malloc(size: usize, caps: u32) -> *mut c_void;
    fn heap_caps_free(memory: *mut c_void);
    fn fast_display_set_gray_doses(doses: Doses);
}
fn rank(x: usize, y: usize) -> usize {
    let mut salt = ((y >> 3) * 25 + (x >> 3)) as u32;
    salt = salt.wrapping_add(1).wrapping_mul(0x9e3779b9);
    salt = (salt ^ (salt >> 16)).wrapping_mul(0x85ebca6b);
    salt ^= salt >> 13;
    usize::from(RANKS[((y + salt as usize) & 7) * 8 + ((x + (salt >> 3) as usize) & 7)])
}
mod tiles;
use tiles::{copy_anchor, flips, half, mark, neighbors, spread, tiles};
fn valid_tuning(t: &Recovery) -> bool {
    matches!(t.black_pulses, 1 | 2 | 4 | 6)
        && (4..=8).contains(&t.light_halves)
        && (2..=4).contains(&t.dark_halves)
        && matches!(t.groups, 2 | 4 | 8 | 16)
        && matches!(t.tile_edge, 8 | 16)
}
impl Groups {
    fn rows(&self) -> usize {
        if self.small_tiles { 18 } else { 9 }
    }
    fn edge(&self) -> usize {
        if self.small_tiles { 8 } else { 16 }
    }
    fn per(&self) -> usize {
        if self.small_tiles { 2 } else { 1 }
    }
    fn all(&self) -> u32 {
        if self.small_tiles {
            (1 << 20) - 1
        } else {
            (1 << 10) - 1
        }
    }
}

/// # Safety
/// packed is null or points to a readable packed emulator frame; tuning is null or initialized. The
/// returned handle is owned by the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_recovery_create(
    packed: *const u8,
    tuning: *const Recovery,
    scene_refresh: bool,
) -> *mut GrayRecovery {
    // SAFETY: the caller supplies null or an initialized Recovery for the duration of this copy.
    let Some(tuning) = (unsafe { tuning.as_ref() }) else {
        return ptr::null_mut();
    };
    if !valid_tuning(tuning) || packed.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: the requested heap block covers the handle and its fixed-size integer mask arrays.
    let memory = unsafe { heap_caps_malloc(mem::size_of::<GrayRecovery>(), (1 << 10) | (1 << 2)) }
        .cast::<GrayRecovery>();
    if memory.is_null() {
        return memory;
    }
    // SAFETY: this fresh, aligned allocation is disjoint from the 5760-byte input.
    // Groups contains only integers, bools and arrays, all valid when zeroed.
    unsafe {
        ptr::write_bytes(memory, 0, 1);
        ptr::addr_of_mut!((*memory).tuning).write(*tuning);
        let s = &mut (*memory).groups;
        s.groups = tuning.groups as usize;
        s.black_samples = u32::from(tuning.black_pulses).div_ceil(2);
        s.expire_paths = !tuning.keep_paths;
        s.small_tiles = tuning.tile_edge == 8;
        s.one_pass = scene_refresh;
        s.quiet = QUIET;
        ptr::copy_nonoverlapping(packed, s.previous.as_mut_ptr().cast(), GROUP_BYTES);
        ptr::copy_nonoverlapping(packed, s.anchor.as_mut_ptr().cast(), GROUP_BYTES);
        for j in 0..GROUP_BYTES * 4 {
            let group = rank(j % 160, j / 160) * s.groups / 64;
            s.masks[group][j / 16] |= 1 << (2 * (j % 16));
        }
    }
    memory
}
/// # Safety
/// recovery is a live unique handle. packed is a separate, exclusively owned, initialized 5760-byte frame.
/// Previous display dose use has completed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_recovery_frame(recovery: *mut GrayRecovery, packed: *mut u8) -> bool {
    // SAFETY: the frame operation exclusively borrows the live recovery handle.
    let recovery = unsafe { &mut *recovery };
    let s = &mut recovery.groups;
    // SAFETY: Image has alignment one and spans the caller's complete 160 by 144 two-bit frame.
    let image = unsafe { &mut *packed.cast::<Image>() };
    let launched = s.frame(image);
    let mask = |index: usize, selected: bool| {
        if selected {
            s.black[index].as_ptr().cast()
        } else {
            ptr::null()
        }
    };
    // SAFETY: selected masks are handle-owned arrays valid until the next frame or destruction.
    unsafe {
        fast_display_set_gray_doses(Doses {
            launched: mask(0, launched),
            released: mask(1, s.releasing),
            returning: [mask(2, s.returning[0]), mask(3, s.returning[1])],
            black: recovery.tuning.black_pulses,
            light_halves: recovery.tuning.light_halves,
            dark_halves: recovery.tuning.dark_halves,
        });
    }
    launched
}
/// # Safety
/// recovery is null or a live uniquely owned handle returned by gray_recovery_create. No pending user may
/// access its mask buffers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_recovery_destroy(recovery: *mut GrayRecovery) {
    if recovery.is_null() {
        return;
    }
    // SAFETY: the caller drained display work. Clear every retained mask before freeing the handle once.
    unsafe {
        fast_display_set_gray_doses(Doses {
            launched: ptr::null(),
            released: ptr::null(),
            returning: [ptr::null(); 2],
            black: 0,
            light_halves: 0,
            dark_halves: 0,
        });
        heap_caps_free(recovery.cast());
    }
}
