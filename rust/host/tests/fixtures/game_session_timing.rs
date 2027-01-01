#[path = "support/session_display.rs"]
mod display;
#[path = "support/panel.rs"]
mod panel;
#[path = "game_session_timing/script.rs"]
mod script;
use crate::{
    fake_game_audio::*,
    fake_gb_emulator::fake_gb_reset,
    fake_input::{fake_input_boot_event, fake_input_connected},
};
use display::*;
use inkboy_core::{
    display_config::*,
    fast_display::wake_time,
    game_session::{fixtures::*, game_session_play, inkboy_game_state_dirty},
};
use panel::*;
unsafe extern "C" {
    static mut host_delay_early_us: i64;
    static mut host_task_priority: u32;
    fn screen_updates() -> u32;
}

fn start(early: i64, mode: u32, scenario: u32, budget: u8) {
    // SAFETY: The test owns the screen and installs its callbacks before driving playback.
    unsafe {
        assert!(screen_close());
        host_fakes_reset();
        host_panel_reset();
        host_delay_early_us = early;
        host_panel.scan_us = if mode == 1 { 14000 } else { 30000 };
        host_panel.resume_us = 120000;
        host_panel.full_us = 10000;
        host_panel.min_gap_fast_us = if mode == 0 { 30000 } else { 0 };
        host_panel.on_full = Some(script::full);
        host_panel.fail_scan_at = if scenario == 2 { 3 } else { 0 };
        host_panel.before_scan = if mode == 0 {
            Some(script::before)
        } else {
            None
        };
        fake_input_boot_event = Some(script::boot);
        fake_input_connected = Some(script::connected);
        display_config_set(&DisplayConfig {
            mode,
            dither_black_pulses: budget,
            dither_white_pulses: budget,
            graphics: 2,
            ..std::mem::zeroed()
        });
        script::reset(scenario);
        setup(4);
        fake_gb_reset();
        fake_audio_playing_on = 0;
        fake_audio_playing_off = 0;
        assert!(start_writer());
    }
}
fn queue(scenario: u32) {
    let result = game_session_play();
    // SAFETY: The virtual scheduler records task priority on the same thread as these assertions.
    unsafe {
        assert!(host_task_priority == 1);
        if scenario == 2 {
            assert!(screen_failed());
            return;
        }
        assert!(!screen_failed() && paused());
        assert_eq!(screen_updates(), 0);
        assert!(host_panel.fulls == 1);
        assert_eq!(result, if scenario == 3 { 3 } else { 1 });
        let trace = script::read();
        if scenario == 0 {
            assert!(host_panel.analog_offs >= 1 && host_panel.resumes >= 1);
            assert!(trace.samples >= 42 && host_panel.any_hold);
        }
        if scenario == 4 {
            assert!(trace.steady >= 18 && trace.shortest >= 32334 && trace.longest <= 34334)
        }
        let before = host_panel.fulls;
        host_panel.before_scan = None;
        home(true);
        assert!(host_panel.fulls == before);
        let mut remaining = 0;
        while screen_pending() != 0 {
            remaining += 1;
            assert!(screen_service() >= 0 && remaining < 20);
        }
        assert!(screen_close());
    }
}
fn check_audio() {
    // SAFETY: Playback has returned, leaving audio transition counters stable.
    unsafe {
        assert!(!fake_audio_playing && fake_audio_playing_on == 1 && fake_audio_playing_off == 1)
    }
}
fn long(scenario: u32) {
    // SAFETY: The session and simulated panel are serviced synchronously by this test.
    unsafe {
        assert!(game_session_play() == 1 && !screen_failed() && paused() && !host_panel.analog);
        assert!(host_task_priority == 1);
        assert!(
            host_panel.fulls == 1
                && host_panel.scans > 2400
                && host_clock_us - script::read().origin > 120_000_000
        );
        assert!(inkboy_game_state_dirty());
        check_audio();
        assert!(host_panel.continuous_enables == 1 && host_panel.continuous_play);
        let max = if scenario == 5 { 4 } else { 5 };
        assert!((4..=max).contains(&issued()));
    }
}
fn standard() {
    // SAFETY: No concurrent scheduler mutates playback or panel state during pause checks.
    unsafe {
        assert!(game_session_play() == 1 && !screen_failed() && paused());
        assert!(host_panel.stock_partials >= 5 && host_panel.scans == 0 && host_panel.fulls == 1);
        assert!(!host_panel.explicit_masks && !host_panel.fast_transport && !host_panel.analog);
        check_audio();
        assert!(host_task_priority == 1);
        let before = host_panel.fulls;
        home(false);
        assert!(host_panel.fulls == before && screen_pending() == 0);
        assert!(screen_close());
    }
}
fn scheduler() {
    let mut deadline = 0;
    let mut admitted = 0;
    for t in (0..1000000).step_by(34000) {
        if t >= deadline {
            deadline = next_image(deadline, t);
            admitted += 1;
            assert!(deadline > t)
        }
    }
    assert_eq!(admitted, 30);
    assert_eq!(next_image(33334, 100000), 100002);
    assert_eq!(next_image(100002, 100000), 100002);
    assert_eq!(wake_time(34000, 33334, 50000, true, 40000), 50000);
    assert_eq!(wake_time(34000, 33334, 100000, true, 40000), 34000);
    assert_eq!(wake_time(34000, 33334, 100000, false, 40000), 100000);
    assert_eq!(wake_time(80000, 90000, 50000, true, 40000), 90000);
}
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let args: Vec<u32> = std::env::args()
        .skip(1)
        .map(|s| s.parse().unwrap())
        .collect();
    let [early, mode, scenario, budget]: [u32; 4] = args.try_into().unwrap();
    let early = i64::from(early);
    scheduler();
    if mode == 2 {
        start(early, mode, 7, 1);
        standard()
    } else if scenario < 5 {
        start(early, mode, scenario, budget as u8);
        queue(scenario)
    } else {
        for _ in 0..2 {
            start(early, mode, scenario, 1);
            long(scenario)
        }
    }
    0
}
