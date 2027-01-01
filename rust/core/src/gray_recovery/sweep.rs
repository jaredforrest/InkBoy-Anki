use super::{Groups, Image, ROWS, half, mark, neighbors, spread};

impl Groups {
    fn tail_word(&mut self, image: &mut Image, i: usize, mask: u32, hold: bool) -> u32 {
        let active = self.black[0][i] & mask;
        if !hold {
            self.black[1][i] = (self.black[1][i] & !mask) | active;
            self.black[0][i] &= !mask;
        } else if active != 0 {
            mark(&mut image[i], active * 3);
        }
        active
    }

    fn tail(&mut self, image: &mut Image, hold: bool) -> bool {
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
                    selected |= self.tail_word(image, i, mask, hold);
                }
            }
        }
        selected != 0
    }
    fn launch(&mut self, image: &mut Image, ready: &[u32; ROWS], whole: bool) -> bool {
        let (small, edge) = (self.small_tiles, self.edge());
        let shift = usize::from(small);
        let (mut started, mut pending) = (0, 0);
        for (row, mut tiles) in ready[..self.rows()].iter().copied().enumerate() {
            let mut active = 0;
            let mut queued = self.regions.pending[row];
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
                        mark(&mut image[i], add * 3);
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

    fn advance_tail(&mut self, image: &mut Image) -> bool {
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
            let selected = self.tail(image, hold);
            if hold {
                return false;
            }
            self.releasing = selected;
        }
        true
    }

    pub(super) fn frame(&mut self, image: &mut Image) -> bool {
        let (rows, all) = (self.rows(), self.all());
        let (blocked, scene) = self.assess(image);
        if !self.advance_tail(image) {
            return false;
        }
        if self.regions.pan_quiet != 0 || (self.broad != 0 && self.broad <= 24) {
            self.sweeping = false;
            return false;
        }
        let (mut queued, mut eligible) = (0, 0);
        let mut ready = [0; ROWS];
        for (row, ready_row) in ready[..rows].iter_mut().enumerate() {
            queued |= self.regions.pending[row];
            *ready_row = self.regions.pending[row] & !neighbors(spread(&blocked, row, rows), all);
            eligible |= *ready_row;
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
        let started = self.launch(image, &ready, whole);
        self.phase = (self.phase + 1) % self.groups;
        if !self.pending || whole {
            self.sweeping = false;
        }
        started
    }
}
