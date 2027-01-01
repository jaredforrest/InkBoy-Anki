//! The worker owns codec and bus handles. Lifecycle code joins before releasing them.
use super::{AudioBlock, c_char, inkboy_audio_worker};
use crate::exclusive::Critical;
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicBool, AtomicPtr, Ordering::SeqCst},
};
type Handle = *mut c_void;
#[cfg(target_arch = "xtensa")]
use crate::target_abi::sdk::CONFIG_XTAL_FREQ;
#[cfg(not(target_arch = "xtensa"))]
const CONFIG_XTAL_FREQ: usize = 40;
#[repr(C)]
#[derive(Clone, Copy)]
struct Config {
    i2s: [i32; 4],
    bus: [i32; 3],
    rail: i32,
    low: bool,
    amp: i32,
    core: i32,
    priority: u32,
    stack: u32,
    blocks: u32,
    dma: u32,
    frames: u32,
    volume: f32,
}
crate::target_abi::layout!(Config, AUDIO_CONFIG_SIZE, AUDIO_CONFIG_ALIGN, amp => AUDIO_CONFIG_amp,
    volume => AUDIO_CONFIG_volume_db,);
const BOARD: Config = Config {
    i2s: [14, 15, 38, 45],
    bus: [0, 47, 48],
    rail: 42,
    low: true,
    amp: 46,
    core: -1,
    priority: 3,
    stack: 4096,
    blocks: 4,
    dma: 6,
    frames: 256,
    volume: -12.,
};
static CONFIG: Critical<Config> = Critical::new(BOARD);
static READY: AtomicBool = AtomicBool::new(false);
static AMP: AtomicBool = AtomicBool::new(false);
static BUS: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static OWNED: AtomicBool = AtomicBool::new(false);
fn config() -> Config {
    CONFIG.with(|v| *v)
}
#[unsafe(no_mangle)]
extern "C" fn game_audio_configure(config: *const Config) -> i32 {
    // SAFETY: The board passes null for defaults or a live aligned configuration copied during this call.
    let cfg = unsafe { config.as_ref().copied().unwrap_or(BOARD) };
    if cfg.blocks == 0 || cfg.dma < 2 || cfg.frames == 0 || cfg.stack == 0 {
        return 0x102;
    }
    if rtos::inkboy_audio_initialized() {
        return 0x103;
    }
    CONFIG.with(|v| *v = cfg);
    0
}
#[unsafe(no_mangle)]
extern "C" fn game_audio_set_volume(db: f32) {
    CONFIG.with(|v| v.volume = db)
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_crystal_hz() -> u32 {
    CONFIG_XTAL_FREQ as u32 * 1_000_000
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_hw_ready() -> bool {
    READY.load(SeqCst)
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_amp_ready() -> bool {
    AMP.load(SeqCst)
}
unsafe extern "C" {
    fn gpio_set_level(pin: i32, value: u32) -> i32;
    fn gpio_hold_dis(pin: i32) -> i32;
    fn i2c_master_get_bus_handle(port: i32, out: *mut Handle) -> i32;
    fn i2c_new_master_bus(config: *const crate::i2c::Bus, out: *mut Handle) -> i32;
    fn i2c_del_master_bus(bus: Handle) -> i32;
    fn esp_err_to_name(err: i32) -> *const c_char;
}
fn check(code: i32) -> Result<(), i32> {
    if code == 0 { Ok(()) } else { Err(code) }
}
fn level(pin: i32, on: bool) -> i32 {
    if pin < 0 {
        0
    } else {
        // SAFETY: Negative pins are skipped and the SDK receives only scalar pin and level arguments.
        unsafe { gpio_set_level(pin, on as u32) }
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_amp(on: bool) {
    if AMP.load(SeqCst) != on {
        level(config().amp, on);
        AMP.store(on, SeqCst);
    }
}
mod power;
use power::power;
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_release() {
    inkboy_audio_amp(false);
    codec::release();
    i2s::release();
    let bus = BUS.swap(ptr::null_mut(), SeqCst);
    if !bus.is_null() && OWNED.swap(false, SeqCst) {
        // SAFETY: The codec device was removed and only a bus created here is destroyed.
        unsafe {
            i2c_del_master_bus(bus);
        }
    }
    let cfg = config();
    level(cfg.rail, cfg.low);
    READY.store(false, SeqCst);
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_codec_start(rate: u32) -> bool {
    let cfg = config();
    let result = power(cfg)
        .and_then(|_| i2s::start(cfg, rate))
        .and_then(|_| codec::start(cfg, rate));
    if let Err(err) = result {
        // SAFETY: The SDK accepts integer error codes and returns a static name for logging.
        let name = unsafe { esp_err_to_name(err) };
        log!(
            b'W',
            c"Audio hardware unavailable (%s); continuing silently",
            name
        );
        inkboy_audio_release();
        return false;
    }
    READY.store(true, SeqCst);
    true
}
mod codec;
mod i2s;
mod rtos;
