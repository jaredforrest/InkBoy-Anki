#[cfg(feature = "physical-test")]
use super::benchmark;
#[cfg(target_arch = "xtensa")]
use super::vTaskDelete;
use super::{
    COMPLETED, CORE, DEADLINE, EMULATED, Handle, IMAGE_PERIOD, PAUSED, PUBLISH, SeqCst, TASK,
    TASK_LOCK, c_char, esp_timer_get_time, game_audio_submit, gb_emulator_audio_samples,
    gb_emulator_buttons, gb_emulator_diagnostics, gb_emulator_error, gb_emulator_frame,
    gb_emulator_pixels, input_buttons, input_report_count, latest_frame_publish, ptr, screen_fail,
    screen_failed, vTaskDelay, wait, xTaskGetCurrentTaskHandle,
};

// Preserve the exact rational DMG cadence without overflowing at high frame counts.
fn elapsed(frames: u32) -> i64 {
    const NUM: i64 = 70224 * 1_000_000;
    const HZ: i64 = 4194304;
    i64::from(frames) * (NUM / HZ) + i64::from(frames) * (NUM % HZ) / HZ
}
fn render_needed(epoch: i64, frames: u32, start: i64, cost: i64) -> bool {
    let mut deadline = DEADLINE.with(|d| *d);
    if deadline == 0 || cost == 0 || start >= deadline {
        return true;
    }
    if start + cost > deadline {
        deadline += IMAGE_PERIOD
    }
    let next = (epoch + elapsed(frames.wrapping_add(1))).max(start + cost);
    // Tick rounding and planner preemption can consume two milliseconds.
    next + cost + 2000 > deadline
}

fn buttons() -> u8 {
    #[cfg(feature = "physical-test")]
    if let Some(value) = benchmark::buttons() {
        return value;
    }
    unsafe { input_buttons() }
}

fn frame(render: bool, audio: &mut [i16; 524], reported: &mut bool) -> Option<bool> {
    let (ok, count, d) = CORE.with(|| unsafe {
        if PAUSED.load(SeqCst) {
            return None;
        }
        gb_emulator_buttons(buttons());
        let ok = gb_emulator_frame(!render);
        let count = if ok {
            gb_emulator_audio_samples(audio.as_mut_ptr(), audio.len())
        } else {
            0
        };
        let diagnostic = gb_emulator_diagnostics();
        EMULATED.fetch_add(1, SeqCst);
        if ok && render && PUBLISH.load(SeqCst) {
            latest_frame_publish(&raw mut COMPLETED, gb_emulator_pixels());
        }
        Some((ok, count, diagnostic))
    })?;
    if !ok {
        log!(
            b'E',
            c"PLAYER_CORE_ERROR,code,%d,argument,0x%04x,pc,0x%04x",
            d.error,
            u32::from(d.argument),
            u32::from(d.pc)
        );
        unsafe { screen_fail() }
        return Some(false);
    }
    if count != 0 {
        unsafe { game_audio_submit(audio.as_ptr(), count) }
    }
    if !*reported && (d.reads != 0 || d.writes != 0) {
        log!(
            b'I',
            c"PLAYER_UNUSED_IO,address,0x%04x,pc,0x%04x,reads,%u,writes,%u",
            u32::from(d.address),
            u32::from(d.first_pc),
            d.reads,
            d.writes
        );
        *reported = true;
    }
    Some(true)
}

#[derive(Default)]
struct Clock {
    epoch: i64,
    last_log: i64,
    frames: u32,
    log_frames: u32,
    cpu: i64,
    cost: i64,
    reported: bool,
    skipped: bool,
}
impl Clock {
    fn begin() -> Self {
        let epoch = esp_timer_get_time();
        Self {
            epoch,
            last_log: epoch,
            ..Self::default()
        }
    }
    fn pace(&mut self, start: i64, render: bool) {
        let spent = esp_timer_get_time() - start;
        self.cpu += spent;
        if render {
            self.cost = spent
        }
        self.skipped = !render;
        self.frames = self.frames.wrapping_add(1);
        self.log_frames += 1;
        let remaining = self.epoch + elapsed(self.frames) - esp_timer_get_time();
        // Always yield at least one tick for the watchdog and idle task.
        unsafe { vTaskDelay(((remaining + 999) / 1000).max(1) as u32) }
        let now = esp_timer_get_time();
        if now - self.last_log >= 5_000_000 {
            log!(
                b'I',
                c"PLAYER_CLOCK,frames,%u,elapsed_us,%lld,cpu_us,%lld,total_frames,%u,reports,%u",
                self.log_frames,
                now - self.last_log,
                self.cpu,
                EMULATED.load(SeqCst),
                input_report_count()
            );
            self.last_log = now;
            self.log_frames = 0;
            self.cpu = 0;
        }
    }
}
pub(super) extern "C" fn run(_: Handle) {
    let mut clock = Clock::begin();
    let mut audio = [0; 524];
    while !screen_failed() {
        if PAUSED.load(SeqCst) {
            // Notifications latch. Rebase after waking to avoid playing catch-up.
            if !wait() {
                return;
            }
            clock = Clock::begin();
            continue;
        }
        let start = esp_timer_get_time();
        let render = clock.skipped || render_needed(clock.epoch, clock.frames, start, clock.cost);
        match frame(render, &mut audio, &mut clock.reported) {
            None => continue,
            Some(false) => break,
            Some(true) => clock.pace(start, render),
        }
    }
    log!(
        b'E',
        c"Emulator stopped, core error %d",
        gb_emulator_error()
    );
    TASK_LOCK.with(|| unsafe {
        if TASK == xTaskGetCurrentTaskHandle() {
            TASK = ptr::null_mut()
        }
    });
    #[cfg(target_arch = "xtensa")]
    unsafe {
        vTaskDelete(ptr::null_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_clock_preserves_fractional_ticks_across_long_sessions() {
        for frames in [0, 1, 30, 60, 60 * 60 * 24, u32::MAX] {
            let exact = i128::from(frames) * 70224 * 1_000_000 / 4194304;
            assert_eq!(i128::from(elapsed(frames)), exact);
        }
    }

    #[test]
    fn skip_only_when_the_next_frame_can_serve_the_same_sample() {
        DEADLINE.with(|d| *d = 0);
        assert!(render_needed(0, 0, 0, 1));
        DEADLINE.with(|d| *d = IMAGE_PERIOD);
        assert!(render_needed(0, 0, 0, 0));
        assert!(render_needed(0, 1, IMAGE_PERIOD, 1));
        assert!(!render_needed(0, 0, 0, 2_000));
        assert!(render_needed(0, 0, 0, 16_000));
        // This frame would already miss the sample, so target the following slot.
        assert!(!render_needed(0, 1, 33_000, 2_000));
        DEADLINE.with(|d| *d = 0);
    }
}
