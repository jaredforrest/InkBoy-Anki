//! Host SDK layouts from esp32-ws154/tests/host_fakes and game_audio.h.
use super::*;
use std::ffi::c_void;
#[path = "audio_config.rs"]
mod config;
use config::{BOARD, Config};
#[repr(C)]
struct Channel {
    id: i32,
    role: i32,
    dma: u32,
    frames: u32,
    auto_clear: bool,
}
#[repr(C)]
pub struct StdConfig {
    pub rate: u32,
    clock: i32,
    multiple: u32,
    slot: [i32; 2],
    pins: [i32; 4],
    din: i32,
    flags: u32,
}
#[repr(C)]
struct Bus {
    pins: [i32; 3],
    source: i32,
    glitch: u8,
    flags: u32,
}
#[repr(C)]
struct Task {
    stack: u32,
    priority: u32,
    core: i32,
}
unsafe extern "C" {
    fn game_audio_configure(cfg: *const Config) -> i32;
    static mut fake_audio_channel: Channel;
    pub static mut fake_audio_std: StdConfig;
    static mut fake_audio_bus: Bus;
    static mut host_task_last_create: Task;
    static mut fake_audio_codec_db: f32;
    static mut fake_audio_preload_count: u32;
    static mut fake_audio_preloads: [usize; 8];
    static mut host_gpio_level: [i32; 48];
    fn host_trace_has(needle: *const c_char) -> bool;
    fn host_trace_position(needle: *const c_char) -> i32;
    fn host_trace_clear();
    pub fn host_task_find(name: *const c_char) -> *mut c_void;
    pub fn host_task_run(task: *mut c_void);
    pub fn host_log_count(needle: *const c_char) -> u32;
    pub fn fake_audio_hw_reset();
}
fn has(s: &CStr) -> bool {
    // SAFETY: The borrowed C string stays terminated for this synchronous trace lookup.
    unsafe { host_trace_has(s.as_ptr()) }
}
fn check_config(cfg: Config) {
    // SAFETY: The host bus is idle while this scenario compares recorded pins and configuration.
    unsafe {
        assert_eq!({ fake_audio_bus.pins }, [cfg.i2c_port, cfg.sda, cfg.scl]);
        assert_eq!(
            { fake_audio_std.pins },
            [cfg.mclk, cfg.bclk, cfg.ws, cfg.dout]
        );
        assert_eq!({ fake_audio_channel.dma }, cfg.dma_desc_count);
        assert_eq!({ fake_audio_queue_length }, cfg.queue_blocks);
        assert_eq!({ fake_audio_codec_db }, cfg.volume_db);
        assert_eq!({ host_task_last_create.stack }, cfg.task_stack);
        assert_eq!({ host_task_last_create.priority }, cfg.task_priority);
        assert_eq!(
            { host_task_last_create.core },
            if cfg.task_core < 0 {
                i32::MAX
            } else {
                cfg.task_core
            }
        );
    }
}
pub fn defaults() {
    start();
    assert_eq!(game_audio_init(31250), 0);
    check_config(BOARD);
    assert!(has(c"gpio_config(mask=440000000000,mode=2"));
    // SAFETY: All trace keys are static C literals and the host log is local to the test.
    unsafe {
        let amp = host_trace_position(c"gpio_set_level(46,0)".as_ptr());
        let rail = host_trace_position(c"gpio_set_level(42,1)".as_ptr());
        assert!(0 <= amp && amp < rail && rail < host_trace_position(c"gpio_config".as_ptr()));
        assert!(
            has(c"gpio_set_level(42,0)") && host_gpio_level[42] == 1 && host_gpio_level[46] == 0
        );
        assert!(
            fake_audio_std.clock == 2
                && fake_audio_channel.frames == 256
                && fake_audio_channel.auto_clear
        );
        assert!(!host_task_find(c"game_audio".as_ptr()).is_null());
        assert_eq!(
            host_log_count(c"Audio rail enabled: GPIO 42 = 0 (active low)".as_ptr()),
            1
        );
    }
    game_audio_shutdown();
}
pub fn configured() {
    start();
    let cfg = Config {
        mclk: 1,
        bclk: 2,
        ws: 3,
        dout: 4,
        i2c_port: 1,
        sda: 7,
        scl: 8,
        rail: 21,
        rail_active_low: false,
        amp: 33,
        task_core: 1,
        task_priority: 9,
        task_stack: 3072,
        queue_blocks: 2,
        dma_desc_count: 8,
        dma_frame_count: 256,
        volume_db: -3.,
    };
    // SAFETY: cfg lives through configuration and the test owns the bus and audio state.
    unsafe {
        assert_eq!(game_audio_configure(&cfg), 0);
        assert_eq!(game_audio_init(31250), 0);
        check_config(cfg);
        assert!(has(c"gpio_config(mask=200200000,mode=2") && !has(c"(42,") && !has(c"(46,"));
        assert!(has(c"gpio_set_level(21,1)") && host_gpio_level[21] == 0);
        assert_eq!(
            host_log_count(c"Audio rail enabled: GPIO 21 = 1 (active high)".as_ptr()),
            1
        );
        assert_eq!(game_audio_configure(null()), 0x103);
        assert_eq!(game_audio_configure(&cfg), 0x103);
        assert_eq!(game_audio_init(31250), 0x103);
        play();
        run_task();
        assert_eq!({ fake_audio_preload_count }, 2);
        assert_eq!({ fake_audio_preloads }[..2], [6144, 2048]);
        assert!(host_gpio_level[21] == 1 && host_gpio_level[33] == 1);
        game_audio_shutdown();
        assert!(host_gpio_level[21] == 0 && host_gpio_level[33] == 0);
        assert_eq!(game_audio_configure(null()), 0);
        fake_audio_hw_reset();
        host_trace_clear();
        assert_eq!(game_audio_init(31250), 0);
        check_config(BOARD);
        game_audio_shutdown();
    }
}
pub fn rejected() {
    start();
    for cfg in [
        Config {
            queue_blocks: 0,
            ..BOARD
        },
        Config {
            dma_desc_count: 1,
            ..BOARD
        },
        Config {
            dma_frame_count: 0,
            ..BOARD
        },
        Config {
            task_stack: 0,
            ..BOARD
        },
    ] {
        assert_eq!(unsafe { game_audio_configure(&cfg) }, 0x102);
    }
    assert_eq!(game_audio_init(31250), 0);
    check_config(BOARD);
    game_audio_shutdown();
}
pub fn no_switches() {
    start();
    let cfg = Config { rail: -1, amp: -1, ..BOARD };
    assert_eq!(unsafe { game_audio_configure(&cfg) }, 0);
    assert_eq!(game_audio_init(31250), 0);
    assert!(!has(c"gpio_config") && !has(c"gpio_set_level") && !has(c"gpio_hold_dis"));
    // SAFETY: Playback callbacks finish before the fixed C log keys are queried.
    unsafe {
        assert_eq!(host_log_count(c"Audio rail enabled".as_ptr()), 0);
        assert_eq!(host_log_count(c"hardware ready".as_ptr()), 1);
    }
    game_audio_shutdown();
}
