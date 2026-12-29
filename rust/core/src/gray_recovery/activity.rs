use super::{
    EXPIRY, GROUP_BYTES, Groups, QUIET, ROWS, Regions, WORDS, flips, neighbors, ptr, spread, tiles,
    word,
};

impl Groups {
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
        for (row, activity_row) in activity[..self.rows()].iter_mut().enumerate() {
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
            *activity_row = touched;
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

    pub(super) unsafe fn assess(&mut self, image: *const u8) -> ([u32; ROWS], bool) {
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
        (blocked, scene)
    }
}
