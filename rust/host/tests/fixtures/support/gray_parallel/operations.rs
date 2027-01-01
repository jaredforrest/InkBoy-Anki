//! Both sides consume identical inputs but own independent state and masks.
use super::*;
use inkboy_core::gray_parallel::gray_plan_parallel_prepare_pair;
unsafe extern "C" {
    fn gray_plan_parallel_seed(p: *mut Plan, binary: *const u8);
    fn gray_plan_parallel_target(p: *mut Plan, binary: *const u8, game: *const u8);
    fn gray_plan_parallel_masks(p: *const Plan, b: *mut u8, w: *mut u8) -> u32;
    fn gray_plan_parallel_prepare(
        p: *mut Plan,
        binary: *const u8,
        game: *const u8,
        b: *mut u8,
        w: *mut u8,
    ) -> u32;
    fn gray_plan_parallel_complete(p: *mut Plan, b: *const u8, w: *const u8);
    fn gray_plan_parallel_complete_pair(
        p: *mut Plan,
        b: *const u8,
        w: *const u8,
        fb: *const u8,
        fw: *const u8,
    );
    fn gray_plan_parallel_complete_begin(
        p: *mut Plan,
        b: *const u8,
        w: *const u8,
        fb: *const u8,
        fw: *const u8,
    ) -> bool;
    fn gray_plan_parallel_complete_join();
}
impl Suite {
    pub(super) fn attach(&mut self, on: bool) {
        for s in [&mut self.old, &mut self.new] {
            s.plan.history = if on {
                s.history.as_mut_ptr()
            } else {
                ptr::null_mut()
            }
        }
    }
    pub(super) fn seed(&mut self) {
        // SAFETY: Both plans own independent history buffers and borrow a complete seed plane.
        unsafe {
            gray_plan_seed(&mut *self.old.plan, self.binary.as_ptr());
            gray_plan_parallel_seed(&mut *self.new.plan, self.binary.as_ptr())
        }
    }
    fn image(&self, on: bool) -> *const u8 {
        if on { self.game.as_ptr() } else { ptr::null() }
    }
    pub(super) fn target(&mut self, on: bool) {
        let g = self.image(on);
        let a = self.binary.as_ptr();
        // SAFETY: The input pointers refer to fixture frames or the supported null game image.
        unsafe {
            gray_plan_target(&mut *self.old.plan, a, g);
            gray_plan_parallel_target(&mut *self.new.plan, a, g)
        }
    }
    fn equal(&self, step: usize, old: u32, new: u32, pair: bool) {
        assert_eq!(old, new, "active count step {step}");
        for i in 0..if pair { 4 } else { 2 } {
            assert!(
                self.old.masks[i] == self.new.masks[i],
                "mask {i} step {step}"
            )
        }
    }
    pub(super) fn masks(&mut self, step: usize) {
        let [b, w, ..] = &mut self.old.masks;
        // SAFETY: The serial plan is separate from both writable mask arrays.
        let rc = unsafe { gray_plan_masks(&*self.old.plan, b.as_mut_ptr(), w.as_mut_ptr()) };
        let [b, w, ..] = &mut self.new.masks;
        let nc =
            // SAFETY: Parallel output uses the second plan's independent pair of full-size masks.
            unsafe { gray_plan_parallel_masks(&*self.new.plan, b.as_mut_ptr(), w.as_mut_ptr()) };
        self.equal(step, rc, nc, false);
    }
    pub(super) fn prepare(&mut self, step: usize, on: bool, hold: Option<u32>) {
        let g = self.image(on);
        let a = self.binary.as_ptr();
        let [b, w, fb, fw] = &mut self.old.masks;
        let p = &mut *self.old.plan;
        // SAFETY: Four disjoint masks and the borrowed input planes outlive serial preparation.
        let rc = unsafe {
            match hold {
                Some(h) => gray_plan_prepare_pair(
                    p,
                    a,
                    g,
                    &inkboy_core::gray_doses::Scans {
                        black: b.as_mut_ptr(),
                        white: w.as_mut_ptr(),
                        follow_black: fb.as_mut_ptr(),
                        follow_white: fw.as_mut_ptr(),
                    },
                    h,
                ),
                None => gray_plan_prepare(p, a, g, b.as_mut_ptr(), w.as_mut_ptr()),
            }
        };
        let [b, w, fb, fw] = &mut self.new.masks;
        let p = &mut *self.new.plan;
        // SAFETY: Parallel preparation uses independent writable state with the same live inputs.
        let nc = unsafe {
            match hold {
                Some(h) => gray_plan_parallel_prepare_pair(
                    p,
                    a,
                    g,
                    &inkboy_core::gray_doses::Scans {
                        black: b.as_mut_ptr(),
                        white: w.as_mut_ptr(),
                        follow_black: fb.as_mut_ptr(),
                        follow_white: fw.as_mut_ptr(),
                    },
                    h,
                ),
                None => gray_plan_parallel_prepare(p, a, g, b.as_mut_ptr(), w.as_mut_ptr()),
            }
        };
        self.equal(step, rc, nc, hold.is_some());
    }
    pub(super) fn complete(&mut self, pair: bool) {
        let [b, w, fb, fw] = self.old.masks.each_ref().map(|m| m.as_ptr());
        // SAFETY: Each side keeps its masks and history alive through the completion join.
        unsafe {
            if pair {
                gray_plan_complete_pair(&mut *self.old.plan, b, w, fb, fw)
            } else {
                gray_plan_complete(&mut *self.old.plan, b, w)
            }
            let [b, w, fb, fw] = self.new.masks.each_ref().map(|m| m.as_ptr());
            let p = &mut *self.new.plan;
            let (fb, fw) = if pair {
                (fb, fw)
            } else {
                (ptr::null(), ptr::null())
            };
            let request = self.force || {
                self.alternate = !self.alternate;
                !self.alternate
            };
            if request && gray_plan_parallel_complete_begin(p, b, w, fb, fw) {
                gray_plan_parallel_complete_join();
                self.joined += 1;
            } else if pair {
                gray_plan_parallel_complete_pair(p, b, w, fb, fw)
            } else {
                gray_plan_parallel_complete(p, b, w)
            }
        }
    }
    pub(super) fn deliver(&mut self, step: usize, on: bool, hold: Option<u32>) {
        self.prepare(step, on, hold);
        self.complete(hold.is_some());
        self.compare(step)
    }
    pub(super) fn implicit_join(&mut self) {
        for i in 0..5000 {
            self.binary[i] ^= self.rand() as u8
        }
        self.prepare(3100, false, None);
        let [b, w, ..] = &self.old.masks;
        let [x, y, ..] = &mut self.new.masks;
        let p = &raw mut *self.new.plan;
        let (x, y) = (x.as_mut_ptr(), y.as_mut_ptr());
        // SAFETY: Both mask slices remain live and disjoint from the mutable serial state.
        unsafe {
            gray_plan_complete(&mut *self.old.plan, b.as_ptr(), w.as_ptr());
            assert!(gray_plan_parallel_complete_begin(
                p,
                x,
                y,
                ptr::null(),
                ptr::null()
            ));
            let [b, w, ..] = &mut self.old.masks;
            let rc = gray_plan_masks(&*self.old.plan, b.as_mut_ptr(), w.as_mut_ptr());
            // This call must join before touching the plan or either mask.
            let nc = gray_plan_parallel_masks(p, x, y);
            self.equal(3101, rc, nc, false);
        }
        self.compare(3101)
    }
}
