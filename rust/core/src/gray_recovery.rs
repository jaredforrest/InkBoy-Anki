//! Regional ghost recovery for idle grayscale game content. The packed game
//! image remains emulator-owned; only the display's copy is modified.
use crate::{display_config::Recovery, gray_doses::Doses};
use core::{ffi::c_void, mem, ptr};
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
fn flips(diff: u32) -> u32 {
    (diff | (diff >> 1)) & 0x55555555
}
fn tiles(word: u32, small: bool) -> u32 {
    if small {
        u32::from(word & 0xffff != 0) | (u32::from(word >> 16 != 0) << 1)
    } else {
        u32::from(word != 0)
    }
}
fn neighbors(bits: u32, all: u32) -> u32 {
    (bits | (bits << 1) | (bits >> 1)) & all
}
fn spread(bits: &[u32; ROWS], row: usize, rows: usize) -> u32 {
    bits[row]
        | if row != 0 { bits[row - 1] } else { 0 }
        | if row + 1 < rows { bits[row + 1] } else { 0 }
}
fn half(small: bool, tile: usize) -> u32 {
    if !small {
        u32::MAX
    } else if tile & 1 != 0 {
        0xffff0000
    } else {
        0xffff
    }
}
unsafe fn word(image: *const u8, index: usize) -> u32 {
    unsafe { image.cast::<u32>().add(index).read_unaligned() }
}
unsafe fn set_word(image: *mut u8, index: usize, value: u32) {
    unsafe {
        image.cast::<u32>().add(index).write_unaligned(value);
    }
}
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
    unsafe fn scene(&self, image: *const u8) -> bool {
        if self.broad == 0 || self.broad > 24 {
            return false;
        }
        let mut changed = 0;
        let mut regions = 0u32;
        for i in 0..WORDS {
            let diff = flips(unsafe { word(image, i) } ^ self.anchor[i]);
            if diff == 0 {
                continue;
            }
            changed += diff.count_ones();
            let base = i * 4;
            // A word spans four bytes and may straddle the ten-byte region column.
            for j in 0..4 {
                if diff & (0xff << (j * 8)) != 0 {
                    regions |= 1 << (((base + j) / 1440) * 4 + ((base + j) % 40) / 10);
                }
            }
        }
        changed >= GROUP_BYTES as u32 && regions.count_ones() >= 10
    }
    fn track_burst(&mut self, changed: u32) {
        if self.broad == 0 && changed >= (GROUP_BYTES / 2) as u32 {
            self.burst_start = self.slot;
            self.broad = 1;
        } else if self.broad != 0 && self.broad <= 24 {
            self.broad = self.slot.wrapping_sub(self.burst_start).wrapping_add(1);
        }
    }
    unsafe fn fade(&mut self, image: *const u8, changed: bool, black: bool) -> bool {
        let returned = self.from_black && changed;
        if returned {
            self.dirty.fill(0);
            unsafe {
                ptr::copy_nonoverlapping(image, self.anchor.as_mut_ptr().cast(), GROUP_BYTES);
            }
            self.pending = false;
            self.broad = 0;
            self.from_black = false;
        }
        if black {
            self.black_frames = (self.black_frames + 1).min(8);
            self.from_black = self.black_frames >= 8;
        } else {
            self.black_frames = 0;
        }
        returned
    }
    unsafe fn sample(&mut self, image: *const u8, activity: &mut [u32; ROWS]) -> (u32, bool) {
        let (small, edge, per) = (self.small_tiles, self.edge(), self.per());
        let word_mask = (1u32 << per) - 1;
        let mut changed = 0;
        let mut all = u32::MAX;
        for row in 0..self.rows() {
            let (mut touched, mut pending) = (0, 0);
            for y in row * edge..(row + 1) * edge {
                for col in 0..10 {
                    let i = y * 10 + col;
                    let now = unsafe { word(image, i) };
                    let diff = now ^ self.previous[i];
                    all &= now;
                    if diff == 0 {
                        continue;
                    }
                    let shift = col * per;
                    let changed_pixels = flips(diff);
                    let gray = (now ^ (now >> 1)) & 0x55555555;
                    let dirty = (self.dirty[i] | changed_pixels) & gray;
                    self.previous[i] = now;
                    self.dirty[i] = dirty;
                    touched |= tiles(diff, small) << shift;
                    pending |= tiles(dirty, small) << shift;
                    changed += changed_pixels.count_ones();
                    if self.releasing {
                        self.black[1][i] &= !changed_pixels;
                    }
                    if self.returning[0] {
                        self.black[2][i] &= !changed_pixels;
                    }
                    if self.tail != 0 && (self.regions.active[row] >> shift) & word_mask != 0 {
                        self.black[0][i] &= !changed_pixels;
                    }
                }
            }
            activity[row] = touched;
            self.regions.pending[row] |= pending;
            self.pending |= pending != 0;
        }
        (changed, all == u32::MAX)
    }
    fn expire(&mut self) {
        for row in 0..self.rows() {
            let mut tiles = self.regions.trail[row];
            while tiles != 0 {
                let col = tiles.trailing_zeros() as usize;
                tiles &= tiles - 1;
                if self.slot.wrapping_sub(self.regions.born[row][col]) >= EXPIRY {
                    self.regions.trail[row] &= !(1 << col);
                }
            }
        }
    }
    fn block(&mut self, activity: &[u32; ROWS], blocked: &mut [u32; ROWS], changed: u32) {
        let (rows, all, per) = (self.rows(), self.all(), self.per());
        let mut breadth = 0;
        for row in 0..rows {
            if self.expire_paths {
                let mut added = activity[row];
                while added != 0 {
                    let col = added.trailing_zeros() as usize;
                    added &= added - 1;
                    self.regions.born[row][col] = self.slot;
                }
            }
            self.regions.trail[row] |= activity[row];
            let recent = self
                .regions
                .recent
                .iter()
                .fold(0, |bits, entry| bits | entry[row]);
            blocked[row] = recent;
            breadth += recent.count_ones();
        }
        if changed >= (GROUP_BYTES / 2) as u32 || breadth as usize >= rows * per * 10 / 3 {
            self.regions.trail.fill(0);
            self.regions.recent.fill([0; ROWS]);
            self.regions.pan_quiet = QUIET as u8;
            self.regions.after_pan = true;
            return;
        }
        if self.regions.pan_quiet != 0 {
            self.regions.pan_quiet -= 1;
        }
        if self.expire_paths {
            self.expire();
        }
        loop {
            let mut grew = false;
            for row in 0..rows {
                let next = neighbors(spread(blocked, row, rows), all) & self.regions.trail[row];
                grew |= next != blocked[row];
                blocked[row] = next;
            }
            if !grew {
                break;
            }
        }
        self.regions.trail[..rows].copy_from_slice(&blocked[..rows]);
    }
    unsafe fn tail(&mut self, image: *mut u8, hold: bool) -> bool {
        let (small, edge) = (self.small_tiles, self.edge());
        let shift = usize::from(small);
        let mut selected = 0;
        for row in 0..self.rows() {
            let mut tiles = self.regions.active[row];
            while tiles != 0 {
                let tile = tiles.trailing_zeros() as usize;
                tiles &= tiles - 1;
                let mask = half(small, tile);
                let start = row * edge * 10 + (tile >> shift);
                for i in (start..start + edge * 10).step_by(10) {
                    let active = self.black[0][i] & mask;
                    selected |= active;
                    if hold {
                        if active != 0 {
                            unsafe {
                                set_word(image, i, word(image, i) | (active * 3));
                            }
                        }
                    } else {
                        self.black[1][i] = (self.black[1][i] & !mask) | active;
                        self.black[0][i] &= !mask;
                    }
                }
            }
        }
        selected != 0
    }
    unsafe fn launch(&mut self, image: *mut u8, ready: &[u32; ROWS], whole: bool) -> bool {
        let (small, edge) = (self.small_tiles, self.edge());
        let shift = usize::from(small);
        let (mut started, mut pending) = (0, 0);
        for row in 0..self.rows() {
            let mut active = 0;
            let mut queued = self.regions.pending[row];
            let mut tiles = ready[row];
            while tiles != 0 {
                let tile = tiles.trailing_zeros() as usize;
                tiles &= tiles - 1;
                let mask = half(small, tile);
                let start = row * edge * 10 + (tile >> shift);
                let (mut selected, mut remaining) = (0, 0);
                for i in (start..start + edge * 10).step_by(10) {
                    let dirty = self.dirty[i] & mask;
                    let groups = if whole {
                        u32::MAX
                    } else {
                        self.masks[self.phase][i]
                    };
                    let add = dirty & groups;
                    remaining |= dirty & !add;
                    selected |= add;
                    self.black[0][i] = (self.black[0][i] & !mask) | add;
                    if add != 0 {
                        self.dirty[i] &= !add;
                        unsafe {
                            set_word(image, i, word(image, i) | (add * 3));
                        }
                    }
                }
                if selected != 0 {
                    active |= 1 << tile;
                }
                if remaining == 0 {
                    queued &= !(1 << tile);
                }
            }
            self.regions.active[row] = active;
            self.regions.pending[row] = queued;
            started |= active;
            pending |= queued;
        }
        self.pending = pending != 0;
        if started == 0 {
            return false;
        }
        self.starts += 1;
        self.tail = self.black_samples;
        true
    }
    unsafe fn frame(&mut self, image: *mut u8) -> bool {
        let (rows, all) = (self.rows(), self.all());
        let index = self.slot as usize % QUIET;
        self.slot = self.slot.wrapping_add(1);
        let mut activity = [0; ROWS];
        let (changed, black) = unsafe { self.sample(image, &mut activity) };
        self.regions.recent[index] = activity;
        if changed != 0 {
            self.quiet = 0;
            self.track_burst(changed);
        }
        if unsafe { self.fade(image, changed != 0, black) } {
            self.regions = Regions::default();
            activity.fill(0);
        }
        let mut scene = false;
        if changed == 0 && self.quiet < QUIET {
            self.quiet += 1;
            if self.quiet == QUIET {
                scene = unsafe { self.scene(image) };
                unsafe {
                    ptr::copy_nonoverlapping(image, self.anchor.as_mut_ptr().cast(), GROUP_BYTES);
                }
                self.broad = 0;
            }
        }
        let mut blocked = [0; ROWS];
        self.block(&activity, &mut blocked, changed);
        self.returning[1] = self.returning[0];
        self.returning[0] = self.releasing;
        if self.returning[1] {
            self.black.copy_within(2..3, 3);
        }
        if self.releasing {
            self.black.copy_within(1..2, 2);
            self.black[1].fill(0);
        }
        self.releasing = false;
        if self.tail != 0 {
            self.tail -= 1;
            let hold = self.tail != 0;
            let selected = unsafe { self.tail(image, hold) };
            if hold {
                return false;
            }
            self.releasing = selected;
        }
        if self.regions.pan_quiet != 0 || (self.broad != 0 && self.broad <= 24) {
            self.sweeping = false;
            return false;
        }
        let (mut queued, mut eligible) = (0, 0);
        let mut ready = [0; ROWS];
        for row in 0..rows {
            queued |= self.regions.pending[row];
            ready[row] = self.regions.pending[row] & !neighbors(spread(&blocked, row, rows), all);
            eligible |= ready[row];
        }
        self.pending = queued != 0;
        if eligible == 0 {
            self.sweeping = false;
            return false;
        }
        if !self.sweeping {
            self.sweeping = true;
            self.phase = 0;
            self.passes += 1;
        }
        if scene {
            self.scenes += 1;
        }
        let whole = scene || (self.one_pass && self.regions.after_pan);
        self.regions.after_pan = false;
        let started = unsafe { self.launch(image, &ready, whole) };
        self.phase = (self.phase + 1) % self.groups;
        if !self.pending || whole {
            self.sweeping = false;
        }
        started
    }
}
/// # Safety
/// packed is null or points to a readable packed emulator frame; tuning is null or initialized. The returned handle is owned by the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_recovery_create(
    packed: *const u8,
    tuning: *const Recovery,
    scene_refresh: bool,
) -> *mut GrayRecovery {
    let Some(tuning) = (unsafe { tuning.as_ref() }) else {
        return ptr::null_mut();
    };
    if !valid_tuning(tuning) || packed.is_null() {
        return ptr::null_mut();
    }
    let memory = unsafe { heap_caps_malloc(mem::size_of::<GrayRecovery>(), (1 << 10) | (1 << 2)) }
        .cast::<GrayRecovery>();
    if memory.is_null() {
        return memory;
    }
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
/// recovery is a live uniquely borrowed handle and packed points to a writable packed emulator frame. Previous display dose use has completed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_recovery_frame(recovery: *mut GrayRecovery, packed: *mut u8) -> bool {
    let recovery = unsafe { &mut *recovery };
    let s = &mut recovery.groups;
    let launched = unsafe { s.frame(packed) };
    let mask = |index: usize, selected: bool| {
        if selected {
            s.black[index].as_ptr().cast()
        } else {
            ptr::null()
        }
    };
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
/// recovery is null or a live uniquely owned handle returned by gray_recovery_create. No pending user may access its mask buffers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_recovery_destroy(recovery: *mut GrayRecovery) {
    if recovery.is_null() {
        return;
    }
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
