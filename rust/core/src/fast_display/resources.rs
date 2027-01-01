use super::{
    Adaptive, DriveCounters, FRAME, Handle, History, INTERNAL, Mode, NO_MEM, PSRAM, Plan, State,
    c_char, gray_plan_parallel_acceleration_bytes, gray_plan_parallel_active,
    gray_plan_parallel_deinit, gray_plan_parallel_init, heap_caps_calloc, heap_caps_free,
    ffi::{free_internal, largest_internal}, mem, ptr,
};

impl State {
    pub(super) fn resources(&mut self, adaptive: Adaptive) -> i32 {
        if adaptive.history_mode != 0 && self.history.is_null() {
            self.history =
                // SAFETY: The allocation requests one zeroed History per panel pixel and failure is checked.
                unsafe { heap_caps_calloc(40000, mem::size_of::<History>(), PSRAM) }.cast();
            if self.history.is_null() {
                return NO_MEM;
            }
            for i in 0..40000 {
                // SAFETY: The checked allocation contains all 40000 indexed history entries.
                unsafe {
                    (*self.history.add(i)).origin = 4;
                }
            }
        }
        if adaptive.weak_wl != 0 && self.weak.is_null() {
            // SAFETY: Two frame lengths reserve separate normal and special scan masks, checked below.
            self.weak = unsafe { heap_caps_calloc(2, FRAME, INTERNAL) }.cast();
            if self.weak.is_null() {
                return NO_MEM;
            }
        }
        0
    }
    pub(super) fn attach_policy(&mut self) {
        let history = self.adaptive.history_mode != 0;
        // SAFETY: The state owns any allocated plan exclusively during policy attachment.
        if let Some(p) = unsafe { self.gray.as_mut() } {
            if history && p.history != self.history {
                for i in 0..40000 {
                    // SAFETY: History was reserved for the whole panel before attachment and no worker is running.
                    unsafe {
                        self.history.add(i).write(History {
                            origin: 4,
                            ..History::default()
                        });
                    }
                }
            }
            p.history = if history {
                self.history
            } else {
                ptr::null_mut()
            };
            p.history_mode = self.adaptive.history_mode.into();
            p.adaptive = self.adaptive;
            p.adaptive_configured = true;
        }
        if !history {
            // SAFETY: No attached plan uses history after this policy change and null release is allowed.
            unsafe {
                heap_caps_free(self.history.cast());
            }
            self.history = ptr::null_mut();
        }
        if self.adaptive.weak_wl == 0 {
            // SAFETY: Disabling weak waveforms retires the owned mask allocation after scan completion.
            unsafe {
                heap_caps_free(self.weak.cast());
            }
            self.weak = ptr::null_mut();
        }
    }
    pub(super) fn waveform(&self) -> u32 {
        u32::from(self.adaptive.weak_wl)
    }
    pub(super) fn pending(&self, d: Handle) -> u32 {
        if d.is_null() || d != self.owner || self.selected == Mode::Standard {
            return 0;
        }
        let pending = if self.selected == Mode::Gray {
            // SAFETY: Gray mode owns its plan and the last completion was joined under the state guard.
            unsafe { self.gray.as_ref() }.map_or(0, |p| p.pending)
        } else {
            // SAFETY: Dither mode owns its counters for the entire pending query.
            unsafe { self.drive.as_ref() }.map_or(0, |c| c.pending_pixels)
        };
        if pending != 0 {
            pending
        } else {
            u32::from(self.hold_pending)
        }
    }
    pub(super) fn configure_memory(&mut self, mode: Mode) -> i32 {
        let gray = mode == Mode::Gray;
        if gray {
            let error = self.resources(self.adaptive);
            if error != 0 {
                return error;
            }
        }
        if !gray && self.parallel_active {
            // SAFETY: All submitted gray work is joined before switching modes under the state lock.
            unsafe {
                gray_plan_parallel_deinit();
            }
            self.parallel_active = false;
            log!(
                c"PLAYER_GRAY_MEMORY,freed,1,free_after,%u,largest_after,%u",
                free_internal() as u32,
                largest_internal() as u32
            );
        }
        if gray {
            // SAFETY: The previous drive allocation belongs to this state and no scan remains active.
            unsafe {
                heap_caps_free(self.drive.cast());
            }
            self.drive = ptr::null_mut();
            if !self.parallel_active {
                let before = free_internal();
                let largest = largest_internal();
                // SAFETY: The display guard serializes initialization and no parallel planner is active.
                let accelerated = unsafe { gray_plan_parallel_init() };
                self.parallel_active = true;
                // SAFETY: Initialization completed and this state guard excludes teardown during both queries.
                let (parallel, bytes) = unsafe {
                    (gray_plan_parallel_active(), gray_plan_parallel_acceleration_bytes())
                };
                log!(c"PLAYER_GRAY_MEMORY,accelerated,%u,parallel,%u,bytes,%u,free_before,%u,largest_before,\
                    %u,free_after,%u,largest_after,%u",
                    u32::from(accelerated), u32::from(parallel),
                    bytes as u32, before as u32, largest as u32,
                    free_internal() as u32,largest_internal() as u32);
            }
        }
        self.hold_pending = false;
        self.scan_cost = 40000;
        if gray {
            self.allocate_gray()
        } else {
            self.allocate_drive(mode)
        }
    }
    fn allocate_drive(&mut self, mode: Mode) -> i32 {
        if self.drive.is_null() {
            self.drive =
                // SAFETY: The request sizes one zeroed counter structure and allocation failure selects PSRAM.
                unsafe { heap_caps_calloc(1, mem::size_of::<DriveCounters>(), INTERNAL) }.cast();
            let internal = !self.drive.is_null();
            let free = free_internal();
            let largest = largest_internal();
            if self.drive.is_null() {
                self.drive =
                    // SAFETY: The internal attempt failed and the fallback requests identical storage in PSRAM.
                    unsafe { heap_caps_calloc(1, mem::size_of::<DriveCounters>(), PSRAM) }.cast();
            }
            log!(c"PLAYER_DRIVE_MEMORY,mode,%u,bytes,%u,internal,%u,free_internal,%u,largest_internal,%u,ready,%u",
                    mode, mem::size_of::<DriveCounters>()as u32, u32::from(internal), free as u32,
                    largest as u32, u32::from(!self.drive.is_null()));
        }
        if self.drive.is_null() {
            return NO_MEM;
        }
        // SAFETY: Dither allocation succeeded and no parallel worker can still access the retired gray plan.
        unsafe {
            heap_caps_free(self.gray.cast());
        }
        self.gray = ptr::null_mut();
        0
    }
    fn allocate_gray(&mut self) -> i32 {
        if self.gray.is_null() {
            // SAFETY: The request sizes one zeroed plan and the null result selects external memory.
            self.gray = unsafe { heap_caps_calloc(1, mem::size_of::<Plan>(), INTERNAL) }.cast();
            let internal = !self.gray.is_null();
            if self.gray.is_null() {
                // SAFETY: PSRAM supplies the same plan layout and the final null check precedes use.
                self.gray = unsafe { heap_caps_calloc(1, mem::size_of::<Plan>(), PSRAM) }.cast();
            }
            log!(
                c"PLAYER_GRAY_MEMORY,bytes,%u,internal,%u",
                mem::size_of::<Plan>() as u32,
                u32::from(internal)
            );
        }
        if self.gray.is_null() {
            return NO_MEM;
        }
        self.scan_cost = 14000;
        self.costs.fill(0);
        self.cost_next = 0;
        0
    }
}
