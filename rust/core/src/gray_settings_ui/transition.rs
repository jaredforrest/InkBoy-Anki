//! Single display owner. The sweep reuses the paused game's display buffers.
use crate::device_status::esp_timer_get_time;
#[cfg(target_arch = "xtensa")]
use super::esp_log_write;
#[cfg(not(target_arch = "xtensa"))]
use super::{c_char, host_log};
use super::{gray_profile_current, ptr, retarget, screen_failed};
use crate::frame::PACKED_BYTES;
use core::ffi::c_void;
const TRAVEL: i64 = 5_000_000;

unsafe extern "C" {
    fn screen_panel() -> *mut u8;
    fn screen_packed_image() -> *mut u8;
    fn screen_video() -> *mut u8;
    fn screen_close() -> bool;
    fn screen_set_gray_source(p: *const u8);
    fn screen_clean() -> i32;
    fn screen_fail();
    fn screen_updates() -> u32;
    fn screen_lifetime_reached() -> bool;
    fn screen_wait_slot(next: i64);
    fn screen_pending() -> u32;
    fn screen_present(changed: bool) -> bool;
    fn screen_draw_gray_motion_labels(panel: *mut u8, state: u32, paused: bool);
    fn fast_display_set_gray_game(p: *const u8);
    fn gb_video_prepare_gray(video: *mut u8, packed: *const u8, panel: *mut u8) -> u32;
    fn uxTaskPriorityGet(task: *mut c_void) -> u32;
    fn vTaskPrioritySet(task: *mut c_void, priority: u32);
    fn input_buttons() -> u8;
    fn input_hardware_event() -> u32;
    fn input_wait_release();
    fn input_clear_events();
}
mod motion;
use motion::motion;

struct Sweep {
    panel: *mut u8,
    packed: *mut u8,
    video: *mut u8,
    held: u8,
    paused: bool,
    labels: (u32, bool),
    elapsed: i64,
    next: i64,
    last: i64,
}
impl Sweep {
    fn render(&mut self, state: u32, x: u32, force: bool) -> bool {
        let labels = force || self.labels != (state, self.paused);
        self.labels = (state, self.paused);
        // SAFETY: The sweep owns distinct panel, packed and video buffers while gameplay is paused.
        unsafe {
            if labels {
                screen_draw_gray_motion_labels(self.panel, state, self.paused);
            }
            crate::gray_motion::gray_motion_render(self.packed.cast(), x);
            gb_video_prepare_gray(self.video, self.packed, self.panel) != 0 || labels
        }
    }
    fn clean(&mut self) -> bool {
        self.elapsed = 0;
        self.next = 0;
        self.render(0, 0, true);
        // SAFETY: The packed image is retained until the display source is detached at sweep exit.
        unsafe {
            fast_display_set_gray_game(self.packed);
            if screen_clean() != 0 {
                screen_fail();
                return false;
            }
            self.last = esp_timer_get_time();
        }
        // SAFETY: The display owner samples its scalar update counter after cleaning.
        let updates = unsafe { screen_updates() };
        log!(c"PLAYER_GRAY_TEST_CLEAN,updates,%u", updates);
        true
    }
    fn draw(&mut self, now: i64) -> bool {
        let mut changed = false;
        if now >= self.next {
            let (state, x) = motion(self.elapsed);
            changed = self.render(state, x, false);
            log!(
                c"PLAYER_GRAY_TEST_FRAME,time_us,%lld,elapsed_us,%lld,x,%u,state,%u,paused,%u",
                now,
                self.elapsed,
                x,
                state,
                self.paused as u32
            );
            let start = if self.next == 0 { now } else { self.next };
            self.next = start + ((now - start) / 33334 + 1) * 33334;
        }
        // SAFETY: The owner can present the retained image while the sweep is active.
        unsafe { (!changed && screen_pending() == 0) || screen_present(changed) }
    }
    fn run(&mut self) -> Option<u32> {
        while !screen_failed() {
            // SAFETY: The owner checks the open screen lifetime before requesting another frame.
            if unsafe { screen_lifetime_reached() } {
                return Some(1);
            }
            // SAFETY: The display task may yield until its next scheduled slot.
            unsafe { screen_wait_slot(self.next) };
            let now = esp_timer_get_time();
            if !self.paused {
                self.elapsed += now - self.last;
            }
            self.last = now;
            // SAFETY: The menu task consumes hardware events synchronously after clearing stale input.
            let event = unsafe { input_hardware_event() };
            // SAFETY: The active input service returns the current button mask by value.
            let raw = unsafe { input_buttons() };
            let pressed = raw & !self.held;
            self.held = raw;
            if event >= 4 || pressed & 2 != 0 {
                break;
            }
            if event == 2 || pressed & 1 != 0 {
                self.paused = !self.paused;
            }
            if event == 1 || pressed & 8 != 0 {
                self.elapsed = 0;
                self.next = 0;
            }
            let ok = if pressed & 4 != 0 {
                self.clean()
            } else {
                self.draw(now)
            };
            if !ok {
                return None;
            }
        }
        Some(0)
    }
}
#[unsafe(no_mangle)]
extern "C" fn gray_settings_ui_transition_test() {
    // SAFETY: The paused game yields the three static display workspaces for the duration of the sweep.
    let (panel, packed, video) = unsafe { (screen_panel(), screen_packed_image(), screen_video()) };
    // SAFETY: The menu owns the prior display session and closes it before switching sources.
    if !unsafe { screen_close() } {
        return;
    }
    // SAFETY: The RTOS accepts null to select the current task for priority lookup.
    let priority = unsafe { uxTaskPriorityGet(ptr::null_mut()) };
    // SAFETY: The packed workspace survives the sweep. Null changes the calling task priority only.
    unsafe {
        screen_set_gray_source(packed);
        vTaskPrioritySet(ptr::null_mut(), 20);
        input_wait_release();
        input_clear_events();
    }
    let mut sweep = Sweep {
        panel,
        packed,
        video,
        // SAFETY: The initialized input service returns a scalar snapshot after release handling.
        held: unsafe { input_buttons() },
        paused: false,
        labels: (0, false),
        elapsed: 0,
        next: 0,
        last: 0,
    };
    // SAFETY: The screen video workspace includes the packed frame and one extra state byte.
    unsafe { video.write_bytes(0, PACKED_BYTES + 1) };
    sweep.render(0, 0, true);
    // SAFETY: The first frame is fully rendered and retained before the initial presentation.
    let ok = unsafe { screen_present(true) };
    sweep.last = esp_timer_get_time();
    let tuning = gray_profile_current().tuning;
    log!(
        c"PLAYER_GRAY_TEST_BEGIN,mode,%u,travel_us,%lld,retarget_percent,%u,scan_policy,%u",
        crate::display_config::display_config_get().mode,
        TRAVEL,
        retarget(tuning),
        tuning.scan_policy as u32
    );
    let result = if ok { sweep.run() } else { None };
    // SAFETY: The caller unbinds both image pointers and restores its saved priority before returning.
    unsafe {
        fast_display_set_gray_game(ptr::null());
        screen_set_gray_source(ptr::null());
        vTaskPrioritySet(ptr::null_mut(), priority);
        if result.is_none() || screen_failed() {
            screen_close();
        }
    }
    let error = result.is_none() || screen_failed();
    log!(
        c"PLAYER_GRAY_TEST_END,reason,%u,error,%u",
        result.unwrap_or(0),
        error as u32
    );
}
