use super::{
    DriveCounters, FRAME, Handle, History, INTERNAL, Mode, NO_MEM, PSRAM, Plan, State, c_char,
    gray_plan_parallel_acceleration_bytes, gray_plan_parallel_active, gray_plan_parallel_deinit,
    gray_plan_parallel_init, heap_caps_calloc, heap_caps_free, heap_caps_get_free_size,
    heap_caps_get_largest_free_block, mem, ptr,
};

impl State {
    pub(super) fn resources(&mut self, history: bool, buffers: bool) -> i32 {
        if history && self.history.is_null() {
            self.history =
                unsafe { heap_caps_calloc(40000, mem::size_of::<History>(), PSRAM) }.cast();
            if self.history.is_null() {
                return NO_MEM;
            }
            for i in 0..40000 {
                unsafe {
                    (*self.history.add(i)).origin = 4;
                }
            }
        }
        if buffers && self.weak.is_null() {
            self.weak = unsafe { heap_caps_calloc(2, FRAME, INTERNAL) }.cast();
            if self.weak.is_null() {
                return NO_MEM;
            }
        }
        0
    }
    pub(super) fn attach_policy(&mut self) {
        let history = self.adaptive.history_mode != 0;
        if let Some(p) = unsafe { self.gray.as_mut() } {
            if history && p.history != self.history {
                for i in 0..40000 {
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
            unsafe {
                heap_caps_free(self.history.cast());
            }
            self.history = ptr::null_mut();
        }
        if self.adaptive.weak_wl == 0 {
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
            unsafe { self.gray.as_ref() }.map_or(0, |p| p.pending)
        } else {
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
            let error = self.resources(self.adaptive.history_mode != 0, self.adaptive.weak_wl != 0);
            if error != 0 {
                return error;
            }
        }
        if !gray && self.parallel_active {
            unsafe {
                gray_plan_parallel_deinit();
            }
            self.parallel_active = false;
            log!(
                c"PLAYER_GRAY_MEMORY,freed,1,free_after,%u,largest_after,%u",
                unsafe { heap_caps_get_free_size(1 << 11) } as u32,
                unsafe { heap_caps_get_largest_free_block(1 << 11) } as u32
            );
        }
        if gray {
            unsafe {
                heap_caps_free(self.drive.cast());
            }
            self.drive = ptr::null_mut();
            if !self.parallel_active {
                let before = unsafe { heap_caps_get_free_size(1 << 11) };
                let largest = unsafe { heap_caps_get_largest_free_block(1 << 11) };
                let accelerated = unsafe { gray_plan_parallel_init() };
                self.parallel_active = true;
                log!(c"PLAYER_GRAY_MEMORY,accelerated,%u,parallel,%u,bytes,%u,free_before,%u,largest_before,\
                    %u,free_after,%u,largest_after,%u",
                    u32::from(accelerated), u32::from(unsafe{gray_plan_parallel_active()}),
                    unsafe{gray_plan_parallel_acceleration_bytes()}as u32, before as u32, largest as u32,
                    unsafe{heap_caps_get_free_size(1<<11)}as u32,unsafe{heap_caps_get_largest_free_block(1<<11)}as u32);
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
                unsafe { heap_caps_calloc(1, mem::size_of::<DriveCounters>(), INTERNAL) }.cast();
            let internal = !self.drive.is_null();
            let free = unsafe { heap_caps_get_free_size(1 << 11) };
            let largest = unsafe { heap_caps_get_largest_free_block(1 << 11) };
            if self.drive.is_null() {
                self.drive =
                    unsafe { heap_caps_calloc(1, mem::size_of::<DriveCounters>(), PSRAM) }.cast();
            }
            log!(c"PLAYER_DRIVE_MEMORY,mode,%u,bytes,%u,internal,%u,free_internal,%u,largest_internal,%u,ready,%u",
                    mode, mem::size_of::<DriveCounters>()as u32, u32::from(internal), free as u32,
                    largest as u32, u32::from(!self.drive.is_null()));
        }
        if self.drive.is_null() {
            return NO_MEM;
        }
        unsafe {
            heap_caps_free(self.gray.cast());
        }
        self.gray = ptr::null_mut();
        0
    }
    fn allocate_gray(&mut self) -> i32 {
        if self.gray.is_null() {
            self.gray = unsafe { heap_caps_calloc(1, mem::size_of::<Plan>(), INTERNAL) }.cast();
            let internal = !self.gray.is_null();
            if self.gray.is_null() {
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
