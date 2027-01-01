use inkboy_core::game_audio::*;
use std::{
    ffi::{CStr, c_char},
    ptr::null,
};
#[path = "support/audio_setup.rs"]
mod setup;
use setup::*;
unsafe extern "C" {
    fn host_fakes_reset();
    static mut fake_audio_bus_created: u32;
    static mut fake_audio_bus_deleted: u32;
    static mut fake_audio_bus_exists: bool;
    static mut fake_audio_queue_length: u32;
    static mut fake_audio_queued: u32;
    static mut host_tasks_created: u32;
    static game_audio_es8311_playback_regs: [[u8; 2]; 6];
}
fn start() {
    // SAFETY: Reset the isolated host before installing its simulated audio peripherals.
    unsafe {
        host_fakes_reset();
        fake_audio_hw_reset();
    }
}
fn play() {
    game_audio_set_enabled(true);
    game_audio_set_playing(true);
}
fn run_task() {
    // SAFETY: The game_audio task was registered by init and runs on this virtual scheduler.
    unsafe {
        host_task_run(host_task_find(c"game_audio".as_ptr()));
    }
}
fn buses() -> (u32, u32) {
    // SAFETY: The simulated bus has no worker updating the counters during this snapshot.
    unsafe { (fake_audio_bus_created, fake_audio_bus_deleted) }
}
fn bus_ownership() {
    start();
    assert_eq!(game_audio_init(31250), 0);
    assert_eq!(buses(), (1, 1));
    play();
    run_task();
    assert_eq!(buses(), (2, 1));
    game_audio_shutdown();
    assert_eq!(buses(), (2, 2));
    start();
    // SAFETY: This scenario installs the preexisting bus before calling audio setup.
    unsafe {
        fake_audio_bus_exists = true;
    }
    assert_eq!(game_audio_init(31250), 0);
    play();
    run_task();
    game_audio_shutdown();
    assert_eq!(buses(), (0, 0));
    assert_eq!(unsafe { host_log_count(c"hardware ready".as_ptr()) }, 1);
}

fn output_ready() {
    start();
    assert_eq!(game_audio_init(31250), 0);
    assert!(!game_audio_output_ready());
    play();
    assert!(!game_audio_output_ready());
    run_task();
    assert!(game_audio_output_ready());
    game_audio_set_playing(false);
    assert!(!game_audio_output_ready());
    game_audio_shutdown();
}

fn playback_regs() {
    // SAFETY: The linked playback register table has static storage and six entries.
    let regs = unsafe { game_audio_es8311_playback_regs };
    assert_eq!(regs.len(), 6);
    assert_eq!(regs[0], [15, 132]);
    assert_eq!(regs[4], [19, 0]);
    assert_eq!(regs[5], [0, 132]);
}

fn rates() {
    start();
    for rate in [0, 6250, 8000, 22050, 32000, 44100, 48000, 78125] {
        assert_eq!(game_audio_init(rate), 0x102);
    }
    assert_eq!(
        unsafe { (host_tasks_created, fake_audio_queue_length) },
        (0, 0)
    );
    for rate in [15625, 31250] {
        assert_eq!(game_audio_init(rate), 0);
        assert_eq!(unsafe { fake_audio_std.rate }, rate);
        game_audio_shutdown();
    }
}
fn submit() {
    start();
    assert_eq!(game_audio_init(31250), 0);
    let mut buf = [0i16; 525];
    buf[..3].copy_from_slice(&[1, 2, 3]);
    let samples = buf.as_ptr();
    // SAFETY: The live array covers all non-null submissions and the null case exercises rejection.
    unsafe {
        game_audio_submit(samples, 100);
        assert!(fake_audio_queued == 0);
        play();
        game_audio_submit(samples, 525);
        game_audio_submit(samples, 0);
        game_audio_submit(null(), 10);
        assert!(fake_audio_queued == 0);
        game_audio_submit(samples, 524);
        assert!(fake_audio_queued == 1);
        for _ in 0..6 {
            game_audio_submit(samples, 523);
        }
        assert!(fake_audio_queued == 4);
        game_audio_shutdown();
        assert!(fake_audio_queue_length == 4);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    assert_eq!(argc, 2);
    // SAFETY: argc is two, so the process supplies a terminated argv[1].
    match unsafe { CStr::from_ptr(*argv.add(1)) }.to_bytes() {
        b"defaults" => defaults(),
        b"configured" => configured(),
        b"rejected" => rejected(),
        b"no_switches" => no_switches(),
        b"bus_ownership" => bus_ownership(),
        b"playback_regs" => playback_regs(),
        b"output_ready" => output_ready(),
        b"rates" => rates(),
        b"submit" => submit(),
        _ => panic!(),
    }
    0
}
