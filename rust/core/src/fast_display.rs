//! Fast display session, pulse delivery and mode switching. The SSD1681
//! driver remains the only implementation allowed to issue hardware commands.
use crate::{
    display_drive::{
        DriveCounters, drive_counters_complete, drive_counters_prepare, drive_counters_seed,
    },
    exclusive::Exclusive,
    gray_doses::{Doses, Scans, gray_doses_apply},
    gray_plan::{Adaptive, Config, DEFAULT_CONFIG, History, Plan, valid},
    viewport::{CLASSIC, View},
};
use core::{
    cell::UnsafeCell,
    ffi::{c_char, c_void},
    mem, ptr, slice,
};
const FRAME: usize = 5000;
const INTERNAL: u32 = (1 << 11) | (1 << 2);
const PSRAM: u32 = (1 << 10) | (1 << 2);
const INVALID_ARG: i32 = 0x102;
const INVALID_STATE: i32 = 0x103;
const NO_MEM: i32 = 0x101;
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Dither = 0,
    Gray = 1,
    Standard = 2,
}

impl TryFrom<u32> for Mode {
    type Error = ();
    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Dither),
            1 => Ok(Self::Gray),
            2 => Ok(Self::Standard),
            _ => Err(()),
        }
    }
}
type Handle = *mut c_void;
#[repr(C)]
#[derive(Default)]
struct Timing {
    busy: i64,
    activation: i64,
    upload: i64,
    bytes: u32,
}
crate::target_abi::layout!(Timing, SSD1681_TIMING_T_SIZE, SSD1681_TIMING_T_ALIGN,
    busy => SSD1681_TIMING_T_busy_us,
    activation => SSD1681_TIMING_T_activation_us,
    upload => SSD1681_TIMING_T_upload_us,
    bytes => SSD1681_TIMING_T_upload_bytes,
);
#[repr(align(4))]
struct FrameBuffer(UnsafeCell<[u8; FRAME]>);

// SAFETY: The display state guard serializes all access. The hardware and
// parallel worker receive raw pointers, and their completion is joined before
// a buffer can be reused. No references to individual DMA buffers escape.
unsafe impl Sync for FrameBuffer {}

impl FrameBuffer {
    const fn new() -> Self {
        Self(UnsafeCell::new([0; FRAME]))
    }
    fn as_ptr(&self) -> *mut u8 {
        self.0.get().cast()
    }
}
static PREVIOUS: FrameBuffer = FrameBuffer::new();
static BLACK: FrameBuffer = FrameBuffer::new();
static WHITE: FrameBuffer = FrameBuffer::new();
static FOLLOW_BLACK: FrameBuffer = FrameBuffer::new();
static FOLLOW_WHITE: FrameBuffer = FrameBuffer::new();
const EMPTY_DOSES: Doses = Doses {
    launched: ptr::null(),
    released: ptr::null(),
    returning: [ptr::null(); 2],
    black: 0,
    light_halves: 0,
    dark_halves: 0,
};
const DEFAULT_ADAPTIVE: Adaptive = if cfg!(feature = "gdem") {
    Adaptive {
        history_mode: 3,
        weak_wl: 0,
        return_delta: [-2, -1, 0, 0, 0, -1],
        reverse_percent: [150, 0, 150, 200, 0, 0],
    }
} else {
    Adaptive {
        history_mode: 3,
        weak_wl: 0,
        return_delta: [-1, 0, 0, 0, 0, 0],
        reverse_percent: [150, 0, 0, 0, 0, 0],
    }
};
struct State {
    drive: *mut DriveCounters,
    dither_black: u32,
    dither_white: u32,
    gray: *mut Plan,
    parallel_active: bool,
    settings: Config,
    game: *const u8,
    view: View,
    costs: [i64; 8],
    cost_next: usize,
    strength: u32,
    applied_strength: u32,
    immediate: bool,
    last_scans: u32,
    holds: u32,
    adaptive: Adaptive,
    wave_applied: u32,
    history: *mut History,
    weak: *mut u8,
    doses: Doses,
    owner: Handle,
    selected: Mode,
    updates: u32,
    standard_scans: u32,
    prepared: bool,
    last_start: i64,
    hold_pending: bool,
    scan_cost: i64,
}
// SAFETY: State owns the allocated driver resources. The exclusive guard is
// held for every operation that can access its pointers or mutable frame buffers.
// Hardware-facing calls still require the display task's valid handle.
unsafe impl Send for State {}

static STATE: Exclusive<State> = Exclusive::new(State {
    drive: ptr::null_mut(),
    dither_black: 8,
    dither_white: 8,
    gray: ptr::null_mut(),
    parallel_active: false,
    settings: DEFAULT_CONFIG,
    game: ptr::null(),
    view: CLASSIC,
    costs: [0; 8],
    cost_next: 0,
    strength: 0,
    applied_strength: 0,
    immediate: true,
    last_scans: 0,
    holds: if cfg!(feature = "gdem") {
        0x8463
    } else {
        0xe667
    },
    adaptive: DEFAULT_ADAPTIVE,
    wave_applied: 0,
    history: ptr::null_mut(),
    weak: ptr::null_mut(),
    doses: EMPTY_DOSES,
    owner: ptr::null_mut(),
    selected: Mode::Dither,
    updates: 0,
    standard_scans: 0,
    prepared: false,
    last_start: 0,
    hold_pending: false,
    scan_cost: 40000,
});
unsafe extern "C" {
    fn heap_caps_calloc(count: usize, size: usize, caps: u32) -> *mut c_void;
    fn heap_caps_free(memory: *mut c_void);
    fn heap_caps_get_free_size(caps: u32) -> usize;
    fn heap_caps_get_largest_free_block(caps: u32) -> usize;
    fn gray_plan_parallel_init() -> bool;
    fn gray_plan_parallel_deinit();
    fn gray_plan_parallel_active() -> bool;
    fn gray_plan_parallel_acceleration_bytes() -> usize;
    fn gray_plan_parallel_seed(p: *mut Plan, frame: *const u8);
    fn gray_plan_parallel_target(p: *mut Plan, frame: *const u8, game: *const u8);
    fn gray_plan_parallel_prepare(
        p: *mut Plan,
        frame: *const u8,
        game: *const u8,
        b: *mut u8,
        w: *mut u8,
    ) -> u32;
    fn gray_plan_parallel_prepare_pair(
        p: *mut Plan,
        frame: *const u8,
        game: *const u8,
        b: *mut u8,
        w: *mut u8,
        fb: *mut u8,
        fw: *mut u8,
        holds: u32,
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
    fn ssd1681_vendor_adopt(d: Handle, frame: *const u8, len: usize) -> i32;
    fn ssd1681_vendor_full(d: Handle, frame: *const u8, len: usize, timing: *mut Timing) -> i32;
    fn ssd1681_vendor_partial(d: Handle, frame: *const u8, len: usize, timing: *mut Timing) -> i32;
    fn ssd1681_vendor_enable_mixed(d: Handle) -> i32;
    fn ssd1681_vendor_set_mixed_frames(d: Handle, frames: u32) -> i32;
    fn ssd1681_vendor_set_fast_transport(d: Handle, enabled: bool) -> i32;
    fn ssd1681_vendor_gray_frame_rate(d: Handle, code: u32) -> i32;
    fn ssd1681_vendor_gray_strength(d: Handle, preset: u32) -> i32;
    fn ssd1681_vendor_gray_wave_mode(d: Handle, mode: u32) -> i32;
    fn ssd1681_vendor_mixed_resume(d: Handle, timing: *mut Timing) -> i32;
    fn ssd1681_vendor_mixed_scan(
        d: Handle,
        black: *const u8,
        white: *const u8,
        len: usize,
        timing: *mut Timing,
    ) -> i32;
    fn ssd1681_vendor_gray_wave_scan(
        d: Handle,
        black: *const u8,
        white: *const u8,
        special: *const u8,
        len: usize,
        timing: *mut Timing,
    ) -> i32;
    fn ssd1681_vendor_mixed_upload_all_next(d: Handle);
    fn ssd1681_analog_power(d: Handle, on: bool, timing: *mut Timing) -> i32;
    fn esp_timer_get_time() -> i64;
    fn vTaskDelay(ticks: u32);
}
macro_rules! log {
    ($format:expr $(,$arg:expr)*) => {{
        #[cfg(target_arch="xtensa")] #[allow(unused_unsafe)] unsafe {
            unsafe extern "C"{fn esp_log_write(level:i32,tag:*const c_char,format:*const c_char,...);}
            esp_log_write(3,c"fast_display".as_ptr(),$format.as_ptr() $(,$arg)*);
        }
        #[cfg(not(target_arch="xtensa"))] #[allow(unused_unsafe)] unsafe {
            unsafe extern "C"{fn host_log(level:c_char,tag:*const c_char,format:*const c_char,...);}
            host_log(b'I' as c_char,c"fast_display".as_ptr(),$format.as_ptr() $(,$arg)*);
        }
    }}
}
fn now() -> i64 {
    unsafe { esp_timer_get_time() }
}
fn delay(us: i64) {
    if us > 0 {
        unsafe {
            vTaskDelay(((us + 999) / 1000) as u32);
        }
    }
}
fn drive_period(mode: Mode) -> i64 {
    if mode == Mode::Gray { 15000 } else { 30000 }
}
fn adaptive_valid(c: &Adaptive) -> bool {
    c.history_mode <= 3
        && c.weak_wl <= 2
        && c.return_delta.iter().all(|&d| (-3..=3).contains(&d))
        && c.reverse_percent
            .iter()
            .all(|&g| g == 0 || ((50..=200).contains(&g) && g % 25 == 0))
}
impl State {
    fn resources(&mut self, history: bool, buffers: bool) -> i32 {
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
    fn attach_policy(&mut self) {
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
    fn waveform(&self) -> u32 {
        u32::from(self.adaptive.weak_wl)
    }
    fn pending(&self, d: Handle) -> u32 {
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
    fn start_reference(&mut self, d: Handle, frame: *const u8, mode: Mode, adopt: bool) -> i32 {
        if d.is_null() || frame.is_null() {
            return INVALID_ARG;
        }
        self.owner = ptr::null_mut();
        self.prepared = false;
        self.standard_scans = 0;
        let previous = PREVIOUS.as_ptr();
        if adopt {
            unsafe {
                ptr::copy(frame, previous, FRAME);
            }
        }
        let mut timing = Timing::default();
        if mode == Mode::Standard {
            self.hold_pending = false;
            let error = if adopt {
                unsafe { ssd1681_vendor_adopt(d, previous, FRAME) }
            } else {
                unsafe { ssd1681_vendor_full(d, frame, FRAME, &mut timing) }
            };
            if error != 0 {
                return error;
            }
            if !adopt {
                unsafe {
                    ptr::copy(frame, previous, FRAME);
                }
            }
            self.owner = d;
            self.selected = mode;
            self.updates = 0;
            self.last_start = 0;
            return 0;
        }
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
                log!(c"PLAYER_GRAY_MEMORY,accelerated,%u,parallel,%u,bytes,%u,free_before,%u,largest_before,%u,free_after,%u,largest_after,%u",
                    u32::from(accelerated),u32::from(unsafe{gray_plan_parallel_active()}),unsafe{gray_plan_parallel_acceleration_bytes()}as u32,before as u32,largest as u32,
                    unsafe{heap_caps_get_free_size(1<<11)}as u32,unsafe{heap_caps_get_largest_free_block(1<<11)}as u32);
            }
        }
        self.hold_pending = false;
        self.scan_cost = 40000;
        if !gray {
            if self.drive.is_null() {
                self.drive =
                    unsafe { heap_caps_calloc(1, mem::size_of::<DriveCounters>(), INTERNAL) }
                        .cast();
                let internal = !self.drive.is_null();
                let free = unsafe { heap_caps_get_free_size(1 << 11) };
                let largest = unsafe { heap_caps_get_largest_free_block(1 << 11) };
                if self.drive.is_null() {
                    self.drive =
                        unsafe { heap_caps_calloc(1, mem::size_of::<DriveCounters>(), PSRAM) }
                            .cast();
                }
                log!(c"PLAYER_DRIVE_MEMORY,mode,%u,bytes,%u,internal,%u,free_internal,%u,largest_internal,%u,ready,%u",
                    mode,mem::size_of::<DriveCounters>()as u32,u32::from(internal),free as u32,largest as u32,u32::from(!self.drive.is_null()));
            }
            if self.drive.is_null() {
                return NO_MEM;
            }
            unsafe {
                heap_caps_free(self.gray.cast());
            }
            self.gray = ptr::null_mut();
        } else {
            if self.gray.is_null() {
                self.gray = unsafe { heap_caps_calloc(1, mem::size_of::<Plan>(), INTERNAL) }.cast();
                let internal = !self.gray.is_null();
                if self.gray.is_null() {
                    self.gray =
                        unsafe { heap_caps_calloc(1, mem::size_of::<Plan>(), PSRAM) }.cast();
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
        }
        let mut error = if adopt {
            unsafe { ssd1681_vendor_adopt(d, previous, FRAME) }
        } else {
            unsafe { ssd1681_vendor_full(d, frame, FRAME, &mut timing) }
        };
        if error == 0 {
            error = unsafe { ssd1681_vendor_enable_mixed(d) };
        }
        if error == 0 {
            error = unsafe { ssd1681_vendor_set_mixed_frames(d, 1) };
        }
        if error == 0 {
            error = unsafe { ssd1681_vendor_set_fast_transport(d, true) };
        }
        if error == 0 && gray {
            error = unsafe { ssd1681_vendor_gray_frame_rate(d, 7) };
        }
        if error == 0 && gray {
            error = unsafe { ssd1681_vendor_gray_strength(d, self.strength) };
        }
        if error == 0 && gray && self.waveform() != 0 {
            error = unsafe { ssd1681_vendor_gray_wave_mode(d, self.waveform()) };
        }
        if error == 0 && gray {
            self.applied_strength = self.strength;
            self.wave_applied = self.waveform();
            unsafe {
                (*self.gray).config = self.settings;
                (*self.gray).view = self.view;
            }
            self.attach_policy();
            unsafe {
                gray_plan_parallel_seed(self.gray, frame);
                if !adopt {
                    gray_plan_parallel_target(self.gray, frame, self.game);
                }
            }
        }
        if error != 0 {
            return error;
        }
        if !gray {
            unsafe {
                drive_counters_seed(self.drive, frame);
            }
        }
        if !adopt {
            unsafe {
                ptr::copy(frame, previous, FRAME);
            }
        }
        self.owner = d;
        self.selected = mode;
        self.updates = 0;
        self.last_start = 0;
        if !adopt {
            log!(
                c"PLAYER_DISPLAY_FULL,mode,%u,busy_us,%lld",
                mode,
                timing.busy
            );
        }
        0
    }
    fn gray_scan(&self, d: Handle, b: *const u8, w: *const u8, timing: &mut Timing) -> i32 {
        if self.waveform() == 0 {
            return unsafe { ssd1681_vendor_mixed_scan(d, b, w, FRAME, timing) };
        }
        let mut any = 0;
        let eligibility = unsafe { ptr::addr_of!((*self.gray).weak_wl).cast::<u8>() };
        let special = unsafe { self.weak.add(FRAME) };
        for i in 0..FRAME / 4 {
            unsafe {
                let bits = b.cast::<u32>().add(i).read_unaligned();
                let eligible = eligibility.cast::<u32>().add(i).read_unaligned();
                let weak = bits & eligible;
                self.weak.cast::<u32>().add(i).write_unaligned(bits & !weak);
                special.cast::<u32>().add(i).write_unaligned(weak);
                any |= weak;
            }
        }
        if any == 0 {
            unsafe { ssd1681_vendor_mixed_scan(d, b, w, FRAME, timing) }
        } else {
            unsafe { ssd1681_vendor_gray_wave_scan(d, self.weak, w, special, FRAME, timing) }
        }
    }
    fn gray_update(&mut self, d: Handle, frame: *const u8) -> i32 {
        self.last_scans = 0;
        let period = if self.settings.scan_policy != 0 || self.immediate {
            30000
        } else {
            drive_period(Mode::Gray)
        };
        if self.last_start != 0 {
            delay(self.last_start + period - now());
        }
        let start = now();
        let immediate = self.immediate;
        let holds = self.holds;
        let black = BLACK.as_ptr();
        let white = WHITE.as_ptr();
        let fb = FOLLOW_BLACK.as_ptr();
        let fw = FOLLOW_WHITE.as_ptr();
        let driven = if immediate {
            unsafe {
                gray_plan_parallel_prepare_pair(
                    self.gray, frame, self.game, black, white, fb, fw, holds,
                )
            }
        } else {
            unsafe { gray_plan_parallel_prepare(self.gray, frame, self.game, black, white) }
        };
        if immediate && !self.game.is_null() {
            unsafe {
                gray_doses_apply(
                    self.gray,
                    &self.doses,
                    &Scans {
                        black,
                        white,
                        follow_black: fb,
                        follow_white: fw,
                    },
                );
            }
        }
        self.doses = EMPTY_DOSES;
        if unsafe { (*self.gray).pending } == 0 && !self.hold_pending {
            return 0;
        }
        let mut follow_driven = 0;
        if immediate && driven != 0 {
            for i in 0..FRAME / 4 {
                follow_driven += unsafe {
                    (fb.cast::<u32>().add(i).read_unaligned()
                        | fw.cast::<u32>().add(i).read_unaligned())
                    .count_ones()
                };
            }
        }
        let mut timing = Timing::default();
        let mut hold_timing = Timing::default();
        let resume_start = now();
        let mut error = 0;
        let strength = self.strength;
        if self.applied_strength != strength {
            log!(
                c"PLAYER_GRAY_STRENGTH_BEGIN,from,%u,to,%u",
                self.applied_strength,
                strength
            );
            error = unsafe { ssd1681_analog_power(d, false, &mut timing) };
            log!(
                c"PLAYER_GRAY_STRENGTH_OFF,error,%d,activation_us,%lld",
                error,
                timing.activation
            );
            if error == 0 {
                error = unsafe { ssd1681_vendor_gray_strength(d, strength) };
            }
            if error == 0 {
                self.applied_strength = strength;
                log!(c"PLAYER_GRAY_STRENGTH,preset,%u", strength);
            }
        }
        if error == 0 && self.wave_applied != self.waveform() {
            error = unsafe { ssd1681_analog_power(d, false, &mut timing) };
            if error == 0 {
                error = unsafe { ssd1681_vendor_gray_wave_mode(d, self.waveform()) };
            }
            if error == 0 {
                self.wave_applied = self.waveform();
            }
        }
        if error == 0 && self.prepared {
            error = unsafe { ssd1681_vendor_mixed_resume(d, &mut timing) };
        }
        let masks_done = now();
        let mut overlapped = false;
        if error == 0 {
            overlapped = unsafe {
                gray_plan_parallel_complete_begin(
                    self.gray,
                    black,
                    white,
                    if follow_driven != 0 { fb } else { ptr::null() },
                    if follow_driven != 0 { fw } else { ptr::null() },
                )
            };
            self.last_scans += 1;
            error = self.gray_scan(d, black, white, &mut timing);
        }
        if error != 0 {
            if overlapped {
                unsafe {
                    gray_plan_parallel_complete_join();
                }
            }
            self.owner = ptr::null_mut();
            return error;
        }
        let delivered = now();
        let mut hold_start = 0;
        let mut hold_done = 0;
        if immediate && driven != 0 {
            hold_start = now();
            unsafe {
                ssd1681_vendor_mixed_upload_all_next(d);
            }
            self.last_scans += 1;
            error = self.gray_scan(d, fb, fw, &mut hold_timing);
            hold_done = now();
        }
        if overlapped {
            unsafe {
                gray_plan_parallel_complete_join();
            }
        } else if error == 0 && follow_driven != 0 {
            unsafe {
                gray_plan_parallel_complete_pair(self.gray, black, white, fb, fw);
            }
        } else {
            unsafe {
                gray_plan_parallel_complete(self.gray, black, white);
            }
        }
        self.hold_pending = driven != 0 && (!immediate || error != 0 || follow_driven != 0);
        let end = now();
        let pending = unsafe { (*self.gray).pending };
        if immediate {
            log!(c"PLAYER_GRAY_PAIR,start_us,%lld,end_us,%lld,drive_done_us,%lld,hold_gap_us,%lld,hold_us,%lld,scans,%u,driven,%u,pending,%u,error,%d,follow_driven,%u,hold_mask,%u",
            start,end,delivered,if hold_start!=0{hold_start-delivered}else{0},if hold_start!=0{hold_done-hold_start}else{0},self.last_scans,driven,pending,error,follow_driven,holds);
        }
        self.updates += self.last_scans;
        if error != 0 {
            self.owner = ptr::null_mut();
            return error;
        }
        if self.prepared && masks_done - resume_start < 10000 {
            self.costs[self.cost_next % 8] = end - start + 1000;
            self.cost_next = self.cost_next.wrapping_add(1);
            self.scan_cost = self.costs.iter().copied().fold(14000, i64::max);
        }
        log!(c"PLAYER_GRAY_SCAN,start_us,%lld,end_us,%lld,gap_us,%lld,prepare_us,%lld,transport_us,%lld,complete_us,%lld,busy_us,%lld,driven,%u,pending,%u,hold,%u,immediate,%u,scans,%u",
            start,end,if self.last_start!=0{start-self.last_start}else{0},masks_done-start,delivered-masks_done,end-if hold_done!=0{hold_done}else{delivered},
            timing.busy,driven,pending,u32::from(driven==0),u32::from(immediate),self.last_scans);
        if self.adaptive.history_mode != 0 || self.adaptive.weak_wl != 0 {
            log!(c"PLAYER_GRAY_ADAPTIVE_SCAN,history,%u,weak_wl,%u,work_us,%lld,returns,%u,reversals,%u",
                u32::from(self.adaptive.history_mode),u32::from(self.adaptive.weak_wl),end-start,unsafe{(*self.gray).history_returns},unsafe{(*self.gray).history_reversals});
        }
        self.prepared = true;
        self.last_start = start;
        0
    }
    fn update(&mut self, d: Handle, frame: *const u8) -> i32 {
        if d.is_null() || frame.is_null() {
            return INVALID_ARG;
        }
        if d != self.owner {
            return INVALID_STATE;
        }
        let previous = PREVIOUS.as_ptr();
        let unchanged = unsafe {
            slice::from_raw_parts(previous, FRAME) == slice::from_raw_parts(frame, FRAME)
        };
        if self.selected == Mode::Standard {
            self.standard_scans = 0;
            if unchanged {
                return 0;
            }
            let error = if self.updates >= 30 {
                self.start_reference(d, frame, self.selected, false)
            } else {
                let mut timing = Timing::default();
                let error = unsafe { ssd1681_vendor_partial(d, frame, FRAME, &mut timing) };
                if error == 0 {
                    unsafe {
                        ptr::copy(frame, previous, FRAME);
                    }
                    self.updates += 1;
                }
                error
            };
            if error != 0 {
                self.owner = ptr::null_mut();
                return error;
            }
            self.standard_scans = 1;
            return 0;
        }
        if self.selected == Mode::Gray {
            return self.gray_update(d, frame);
        }
        if !self.hold_pending && unsafe { (*self.drive).pending_pixels } == 0 && unchanged {
            return 0;
        }
        if self.last_start != 0 {
            delay(self.last_start + drive_period(self.selected) - now());
        }
        let start = now();
        let was_prepared = self.prepared;
        let mut timing = Timing::default();
        let mut error = 0;
        if self.prepared {
            error = unsafe { ssd1681_vendor_mixed_resume(d, &mut timing) };
        }
        let activation = now();
        let gap = if self.last_start != 0 {
            activation - self.last_start
        } else {
            0
        };
        let black = BLACK.as_ptr();
        let white = WHITE.as_ptr();
        let driven = unsafe {
            drive_counters_prepare(
                self.drive,
                frame,
                self.dither_black,
                self.dither_white,
                black,
                white,
            )
        };
        let masks_done = now();
        if error == 0 {
            error = unsafe { ssd1681_vendor_mixed_scan(d, black, white, FRAME, &mut timing) };
        }
        if error != 0 {
            self.owner = ptr::null_mut();
            return error;
        }
        let delivered = now();
        unsafe {
            drive_counters_complete(self.drive, black, white);
        }
        self.hold_pending = driven != 0;
        if driven == 0 {
            log!(c"PLAYER_DITHER_HOLD_END,mode,%u", self.selected as u32);
        }
        let cost = now() - activation + 2000;
        if was_prepared && cost > self.scan_cost {
            self.scan_cost = cost;
        }
        log!(c"PLAYER_DITHER_DRIVE,mode,%u,black,%u,white,%u,driven,%u,pending_pixels,%u,prepare_us,%lld,transport_us,%lld,complete_us,%lld",
            self.selected as u32,self.dither_black,self.dither_white,driven,unsafe{(*self.drive).pending_pixels},masks_done-activation,delivered-masks_done,now()-delivered);
        unsafe {
            ptr::copy(frame, previous, FRAME);
        }
        self.prepared = true;
        self.last_start = activation;
        self.updates += 1;
        log!(
            c"PLAYER_DITHER_SCAN,start_us,%lld,end_us,%lld,driven,%u",
            activation,
            now(),
            driven
        );
        log!(
            c"PLAYER_DISPLAY_UPDATE,mode,%u,n,%u,driven,%u,gap_us,%lld,busy_us,%lld,total_us,%lld",
            self.selected as u32,
            self.updates,
            driven,
            gap,
            timing.busy,
            now() - start
        );
        0
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_dither_pulses(black: u32, white: u32) -> i32 {
    if !(1..=8).contains(&black) || !(1..=8).contains(&white) {
        return INVALID_ARG;
    }
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    s.dither_black = black;
    s.dither_white = white;
    0
}
/// # Safety
/// config is null or points to an initialized Adaptive value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_reserve_gray_adaptive(config: *const Adaptive) -> i32 {
    let Some(c) = (unsafe { config.as_ref() }) else {
        return INVALID_ARG;
    };
    if !adaptive_valid(c) {
        return INVALID_ARG;
    }
    STATE.try_lock().map_or(INVALID_STATE, |mut s| {
        s.resources(c.history_mode != 0, c.weak_wl != 0)
    })
}
/// # Safety
/// config is null or points to an initialized Adaptive value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_set_gray_adaptive(config: *const Adaptive) -> i32 {
    let Some(c) = (unsafe { config.as_ref() }) else {
        return INVALID_ARG;
    };
    if !adaptive_valid(c) {
        return INVALID_ARG;
    }
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    let error = s.resources(c.history_mode != 0, c.weak_wl != 0);
    if error != 0 {
        return error;
    }
    s.adaptive = *c;
    s.attach_policy();
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_gray_holds(mask: u32) -> i32 {
    if mask > 0xffff || mask & 0x8421 != 0x8421 {
        return INVALID_ARG;
    }
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    s.holds = mask;
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_gray_last_scans() -> u32 {
    STATE.try_lock().map_or(0, |s| s.last_scans)
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_standard_last_scans() -> u32 {
    STATE.try_lock().map_or(0, |s| s.standard_scans)
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_gray_immediate(enabled: u32) -> i32 {
    if enabled > 1 {
        return INVALID_ARG;
    }
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    s.immediate = enabled != 0;
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_gray_strength(preset: u32) -> i32 {
    if preset > 3 {
        return INVALID_ARG;
    }
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    s.strength = preset;
    0
}
/// # Safety
/// packed is null or points to a complete packed classic frame, which must live until replaced.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_set_gray_game(packed: *const u8) {
    unsafe {
        fast_display_set_gray_game_view(packed, CLASSIC);
    }
}
/// # Safety
/// packed is null or a readable packed frame for view, and remains valid until replaced.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_set_gray_game_view(packed: *const u8, view: View) {
    let view = if view.width == 0 { CLASSIC } else { view };
    let fits = view.width != 0
        && view.height != 0
        && view.x % 4 == 0
        && view.width % 4 == 0
        && u16::from(view.x) + u16::from(view.width) <= 200
        && u16::from(view.y) + u16::from(view.height) <= 200;
    let Some(mut s) = STATE.try_lock() else {
        return;
    };
    s.game = if fits { packed } else { ptr::null() };
    let view = if fits { view } else { CLASSIC };
    s.view = view;
    if let Some(p) = unsafe { s.gray.as_mut() } {
        p.view = view;
    }
}
/// # Safety
/// All non-null mask pointers in doses must remain readable until doses is replaced.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_set_gray_doses(doses: Doses) {
    if let Some(mut s) = STATE.try_lock() {
        s.doses = doses;
    }
}
/// # Safety
/// config is null or points to an initialized Config value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_set_gray_config(config: *const Config) -> i32 {
    let Some(c) = (unsafe { config.as_ref() }) else {
        return INVALID_ARG;
    };
    if !valid(c) {
        return INVALID_ARG;
    }
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    s.settings = *c;
    if let Some(p) = unsafe { s.gray.as_mut() } {
        p.config = *c;
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_pending(d: Handle) -> u32 {
    STATE.try_lock().map_or(0, |s| s.pending(d))
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_wait_slot(d: Handle, deadline: i64) {
    let Some(s) = STATE.try_lock() else {
        return;
    };
    if d.is_null() || d != s.owner {
        return;
    }
    loop {
        let current = now();
        let ready = if s.last_start != 0 {
            s.last_start + drive_period(s.selected)
        } else {
            current
        };
        let earliest = current.max(ready);
        let wake = if s.selected == Mode::Gray
            && s.settings.scan_policy == 0
            && !s.immediate
            && (current >= deadline || (s.pending(d) != 0 && earliest + s.scan_cost <= deadline))
        {
            earliest
        } else {
            deadline.max(ready)
        };
        if current >= wake {
            return;
        }
        delay(wake - current);
    }
}
/// # Safety
/// d is a live display handle and frame is a readable 5000-byte image; caller owns the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_full(d: Handle, frame: *const u8, mode: u32) -> i32 {
    let Ok(mode) = Mode::try_from(mode) else {
        return INVALID_ARG;
    };
    STATE.try_lock().map_or(INVALID_STATE, |mut s| {
        s.start_reference(d, frame, mode, false)
    })
}
/// # Safety
/// d is a live display handle and frame is a readable 5000-byte image matching the panel; caller owns the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_adopt(d: Handle, frame: *const u8, mode: u32) -> i32 {
    let Ok(mode) = Mode::try_from(mode) else {
        return INVALID_ARG;
    };
    STATE.try_lock().map_or(INVALID_STATE, |mut s| {
        s.start_reference(d, frame, mode, true)
    })
}
/// # Safety
/// d is a live display handle and frame is readable for 5000 bytes; caller owns the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_finish(d: Handle, frame: *const u8) -> i32 {
    if d.is_null() || frame.is_null() {
        return INVALID_ARG;
    }
    let Some(mut s) = STATE.try_lock() else {
        return INVALID_STATE;
    };
    s.owner = ptr::null_mut();
    s.prepared = false;
    s.hold_pending = false;
    let mut timing = Timing::default();
    let error = unsafe { ssd1681_vendor_full(d, frame, FRAME, &mut timing) };
    log!(
        c"PLAYER_DISPLAY_FINISH,busy_us,%lld,error,%d",
        timing.busy,
        error
    );
    error
}
/// # Safety
/// d is a live display handle and frame is readable for 5000 bytes; previously supplied gray frame and dose pointers remain valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_update(d: Handle, frame: *const u8) -> i32 {
    STATE
        .try_lock()
        .map_or(INVALID_STATE, |mut s| s.update(d, frame))
}

// Host fixtures inspect pending delivery state after a failed transport.
#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_owner() -> Handle {
    STATE.try_lock().expect("serial fixture").owner
}
#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_counters() -> *mut DriveCounters {
    STATE.try_lock().expect("serial fixture").drive
}
#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_gray() -> *mut Plan {
    STATE.try_lock().expect("serial fixture").gray
}
#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_hold_pending() -> bool {
    STATE.try_lock().expect("serial fixture").hold_pending
}
#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_mask(is_white: bool) -> *const u8 {
    if is_white {
        WHITE.as_ptr()
    } else {
        BLACK.as_ptr()
    }
}
#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_set_prepared(cost: i64) {
    let mut s = STATE.try_lock().expect("serial fixture");
    s.prepared = true;
    s.scan_cost = cost;
}
#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_cost() -> i64 {
    STATE.try_lock().expect("serial fixture").scan_cost
}
#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_last_start() -> i64 {
    STATE.try_lock().expect("serial fixture").last_start
}
#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_strength() -> u32 {
    STATE.try_lock().expect("serial fixture").applied_strength
}
#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_adaptive() -> Adaptive {
    STATE.try_lock().expect("serial fixture").adaptive
}
#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_history() -> *mut History {
    STATE.try_lock().expect("serial fixture").history
}
#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_display_weak_buffers() -> *mut u8 {
    STATE.try_lock().expect("serial fixture").weak
}
