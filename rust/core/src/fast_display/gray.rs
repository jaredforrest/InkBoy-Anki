use super::{
    BLACK, FOLLOW_BLACK, FOLLOW_WHITE, Handle, Mode, State, Timing, WHITE, c_char, delay,
    drive_period, gray_plan_parallel_complete, gray_plan_parallel_complete_begin,
    gray_plan_parallel_complete_join, gray_plan_parallel_complete_pair, now, ptr,
    ssd1681_vendor_mixed_upload_all_next,
};

#[derive(Default)]
struct Delivery {
    start: i64,
    resume_start: i64,
    masks_done: i64,
    delivered: i64,
    hold_start: i64,
    hold_done: i64,
    driven: u32,
    follow_driven: u32,
}
enum Completion { Join, Pair, Single }

impl State {
    pub(super) fn gray_update(&mut self, d: Handle, frame: *const u8) -> i32 {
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
        let Some((driven, follow_driven)) = self.prepare_gray(frame) else {
            return 0;
        };
        let report = Delivery {
            start,
            driven,
            follow_driven,
            ..Default::default()
        };
        self.deliver_gray(d, report)
    }
    fn deliver_gray(&mut self, d: Handle, mut report: Delivery) -> i32 {
        let follow_driven = report.follow_driven;
        let driven = report.driven;
        let black = BLACK.as_ptr();
        let white = WHITE.as_ptr();
        let fb = FOLLOW_BLACK.as_ptr();
        let fw = FOLLOW_WHITE.as_ptr();
        let mut timing = Timing::default();
        let mut hold_timing = Timing::default();
        report.resume_start = now();
        let mut error = self.resume_gray(d, &mut timing);
        report.masks_done = now();
        let mut overlapped = false;
        if error == 0 {
            // SAFETY: The worker borrows a live plan and read-only masks until the join on either exit path.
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
                // SAFETY: Completion started successfully, so drain the worker before invalidating the owner.
                unsafe {
                    gray_plan_parallel_complete_join();
                }
            }
            self.owner = ptr::null_mut();
            return error;
        }
        report.delivered = now();
        if self.immediate && driven != 0 {
            report.hold_start = now();
            // SAFETY: The same live mixed driver handles the follow-up scan after the initial upload.
            unsafe {
                ssd1681_vendor_mixed_upload_all_next(d);
            }
            self.last_scans += 1;
            error = self.gray_scan(d, fb, fw, &mut hold_timing);
            report.hold_done = now();
        }
        let completion = if overlapped {
            Completion::Join
        } else if error == 0 && follow_driven != 0 {
            Completion::Pair
        } else {
            Completion::Single
        };
        self.complete_gray(completion);
        self.finish_gray(report, timing, error)
    }

    fn complete_gray(&mut self, completion: Completion) {
        let black = BLACK.as_ptr();
        let white = WHITE.as_ptr();
        let fb = FOLLOW_BLACK.as_ptr();
        let fw = FOLLOW_WHITE.as_ptr();
        match completion {
            // SAFETY: All uploads have returned and the successful begin must be joined before reuse.
            Completion::Join => unsafe { gray_plan_parallel_complete_join() },
            // SAFETY: No worker is active and the delivered pair retains both mask sets through completion.
            Completion::Pair => unsafe {
                gray_plan_parallel_complete_pair(self.gray, black, white, fb, fw);
            },
            // SAFETY: No worker holds the plan and the initial masks remain readable through accounting.
            Completion::Single => unsafe { gray_plan_parallel_complete(self.gray, black, white) },
        }
    }

    fn finish_gray(&mut self, report: Delivery, timing: Timing, error: i32) -> i32 {
        let Delivery {
            start,
            resume_start,
            masks_done,
            delivered,
            hold_start,
            hold_done,
            driven,
            follow_driven,
        } = report;
        let immediate = self.immediate;
        let holds = self.holds;
        self.hold_pending = driven != 0 && (!immediate || error != 0 || follow_driven != 0);
        let end = now();
        // SAFETY: Delivery has joined any outstanding worker before reading its plan counters.
        let pending = unsafe { (*self.gray).pending };
        if immediate {
            log!(c"PLAYER_GRAY_PAIR,start_us,%lld,end_us,%lld,drive_done_us,%lld,hold_gap_us,%lld,hold_us,\
                %lld,scans,%u,driven,%u,pending,%u,error,%d,follow_driven,%u,hold_mask,%u",
                start, end, delivered, if hold_start != 0 { hold_start - delivered } else { 0 },
                if hold_start != 0 { hold_done - hold_start } else { 0 }, self.last_scans, driven, pending, error,
                follow_driven, holds);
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
        log!(c"PLAYER_GRAY_SCAN,start_us,%lld,end_us,%lld,gap_us,%lld,prepare_us,%lld,transport_us,%lld,\
            complete_us,%lld,busy_us,%lld,driven,%u,pending,%u,hold,%u,immediate,%u,scans,%u",
            start, end, if self.last_start != 0 { start - self.last_start } else { 0 }, masks_done - start,
            delivered - masks_done, end - if hold_done != 0 { hold_done } else { delivered },
            timing.busy,driven,pending,u32::from(driven==0),u32::from(immediate),self.last_scans);
        if self.adaptive.history_mode != 0 || self.adaptive.weak_wl != 0 {
            log!(c"PLAYER_GRAY_ADAPTIVE_SCAN,history,%u,weak_wl,%u,work_us,%lld,returns,%u,reversals,%u",
                u32::from(self.adaptive.history_mode), u32::from(self.adaptive.weak_wl), end - start,
                // SAFETY: The joined planner cannot modify either history counter during this log call.
                unsafe{(*self.gray).history_returns}, unsafe{(*self.gray).history_reversals});
        }
        self.prepared = true;
        self.last_start = start;
        0
    }
}
