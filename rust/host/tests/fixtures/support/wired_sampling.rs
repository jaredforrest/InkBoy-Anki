use super::*;

pub(super) fn debounce_10ms() {
    // SAFETY: The fixture owns the simulated expander and advances the watcher synchronously.
    unsafe {
        wired(1);
        assert!(run_watch() == 0 && int_armed() && input_board_idle());
        let reads = fake_mcp_reads;
        // INT low: the ISR wakes the watcher, which samples every 10 ms while settling.
        fake_mcp_pins(levels(START));
        assert!(!int_armed());
        let polls = run_watch();
        assert!(
            polls >= 1 && polls <= 2 && controller_raw() == START &&
           input_buttons() == 8 /* GB Start */ && fake_mcp_reads > reads
        );
        assert!(!input_board_idle() && int_armed() && controller_status() == 7);
        run_watch();
        assert!(!input_board_idle() && controller_raw() == START); /* Held: nothing polls, INT stays armed. */
        assert!(run_watch() == 0 && int_armed());
        host_clock_us += 5000;
        fake_mcp_pins(levels(0));
        run_watch();
        host_clock_us += 20000;
        assert!(controller_raw() == 0 && input_board_idle());
    }
}

pub(super) fn short_bounce_is_ignored() {
    // SAFETY: Configure the private bus before sampling scripted pin transitions.
    unsafe {
        wired(1);
        fake_mcp_pins(levels(A)); /* Gone again before the next sample. */
        fake_mcp_pins(levels(0));
        host_clock_us += 3000;
        run_watch();
        assert!(controller_raw() == 0 && wired_pad_reports() == 0 && input_board_idle());
        /* Pressed at the first sample, released at the second: never accepted. */
        host_gpio_level[INT] = 1;
        host_delay_hook = None;
        fake_mcp_pins(levels(A));
        input_sample_hardware();
        host_clock_us += 10000;
        fake_mcp_pins(levels(0));
        input_sample_hardware();
        host_clock_us += 10000;
        input_sample_hardware();
        assert!(controller_raw() == 0 && wired_pad_reports() == 0 && input_board_idle());
        /* Pressed at two samples 8 ms or more apart: accepted at the second and notifies. */
        fake_mcp_pins(levels(UP | RIGHT));
        input_sample_hardware();
        assert!(controller_raw() == 0 && !input_board_idle());
        host_clock_us += 7999;
        input_sample_hardware();
        assert!(controller_raw() == 0);
        host_clock_us += 1;
        input_sample_hardware();
        assert!(controller_raw() == (UP | RIGHT) && wired_pad_reports() == 1);
        /* A different press restarts the window. */
        fake_mcp_pins(levels(UP));
        host_clock_us += 10000;
        input_sample_hardware();
        assert!(controller_raw() == (UP | RIGHT));
        host_clock_us += 10000;
        input_sample_hardware();
        assert!(controller_raw() == UP);
    }
}

pub(super) fn int_stuck_low_keeps_sampling() {
    // SAFETY: Only this watcher controls the injected bus state and virtual clock.
    unsafe {
        wired(1);
        fake_mcp_pins(levels(A)); /* INT is now low and stays low until a read succeeds. */
        fake_mcp_read_fails = true;
        let reads = fake_mcp_reads;
        let delays_left = run_limited(watch(), 8);
        assert!(delays_left == 0 && fake_mcp_reads >= reads + 8 && host_gpio_level[INT] == 0);
        assert!(
            !int_armed()
                && host_log_count(c"PLAYER_WIRED,read,failed".as_ptr()) == 1
                && controller_raw() == 0
        );
        let calls = host_gpio_isr_calls; /* Restarting the task repeats its BOOT self-test;
        INT itself never fires again. */
        run_limited(watch(), 8);
        assert!(
            host_gpio_isr_calls == calls + 1 && fake_mcp_reads >= reads + 16 && !input_board_idle()
        );
        fake_mcp_read_fails = false;
        let delays_left = run_limited(watch(), 8);
        assert!(
            delays_left > 0 && controller_raw() == A && int_armed() && host_gpio_level[INT] == 1
        );
    }
}

pub(super) fn unplugged_pad_releases_and_sleeps() {
    // SAFETY: The test sequences expander reads between inline watcher steps.
    unsafe {
        wired(1);
        fake_mcp_pins(levels(RIGHT));
        run_watch();
        assert!(controller_raw() == RIGHT);
        fake_mcp_read_fails = true; /* Pad unplugged: INT floats high, the next wake finds the bus dead. */
        host_clock_us += 1000000;
        run_watch();
        assert!(
            controller_raw() == 0
                && input_buttons() == 0
                && host_log_count(c"PLAYER_WIRED,read,failed".as_ptr()) == 1
        );
        assert!(int_armed() && input_board_idle() && possible() && run_watch() == 0);
        assert!(input_sleep_wakeup(true) == 0 && host_gpio_wake[INT]);
        fake_mcp_read_fails = false; /* Plugged back in: the next INT fall retries and clears the fault. */
        fake_mcp_pins(levels(B));
        run_watch();
        host_clock_us += 20000;
        run_watch();
        assert!(controller_raw() == B && int_armed());
    }
}
// Polling with a stuck interrupt never blocks. Bound the host task explicitly
// so every Rust frame returns normally and the fake scheduler restores state.
static mut BUDGET: Option<u32> = None;
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_host_stop_sampling() -> bool {
    // SAFETY: Only the virtual sampling loop consumes the optional tick budget.
    unsafe {
        if let Some(left) = BUDGET {
            BUDGET = Some(left - 1);
            left == 1
        } else {
            false
        }
    }
}
fn run_limited(task: Task, limit: u32) -> u32 {
    assert!(limit > 0);
    // SAFETY: Publish the new limit before invoking the synchronous watcher.
    unsafe {
        BUDGET = Some(limit);
        host_task_run(task);
        let remaining = BUDGET.unwrap();
        BUDGET = None;
        remaining
    }
}
