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
use crate::target_abi::sdk::{CONFIG_FREERTOS_HZ, CONFIG_XTAL_FREQ};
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
fn power(cfg: Config) -> Result<(), i32> {
    use crate::gpio::{GpioConfig, gpio_config};
    check(level(cfg.amp, false))?;
    check(level(cfg.rail, cfg.low))?;
    let pins = [cfg.amp, cfg.rail];
    let mask = pins
        .iter()
        .filter(|&&p| p >= 0)
        .fold(0, |v, &p| v | 1u64.checked_shl(p as u32).unwrap_or(0));
    if mask != 0 {
        check(unsafe {
            gpio_config(&GpioConfig {
                mask,
                mode: 2,
                pullup: 0,
                pulldown: 0,
                interrupt: 0,
            })
        })?;
    }
    for pin in pins {
        if pin >= 0 {
            check(unsafe { gpio_hold_dis(pin) })?;
        }
    }
    level(cfg.amp, false);
    AMP.store(false, SeqCst);
    level(cfg.rail, cfg.low);
    let [port, sda, scl] = cfg.bus;
    let mut bus = ptr::null_mut();
    let owned = unsafe { i2c_master_get_bus_handle(port, &mut bus) != 0 };
    if owned {
        let spec = crate::i2c::Bus::with_pullups(port, sda, scl);
        check(unsafe { i2c_new_master_bus(&spec, &mut bus) })?;
    }
    BUS.store(bus, SeqCst);
    OWNED.store(owned, SeqCst);
    level(cfg.rail, !cfg.low);
    if cfg.rail >= 0 {
        let polarity = if cfg.low { c"low" } else { c"high" };
        log!(
            b'I',
            c"Audio rail enabled: GPIO %d = %u (active %s)",
            cfg.rail,
            (!cfg.low) as u32,
            polarity.as_ptr()
        );
    }
    #[cfg(target_arch = "xtensa")]
    rtos::inkboy_audio_delay((CONFIG_FREERTOS_HZ * 30 / 1000) as u32);
    #[cfg(not(target_arch = "xtensa"))]
    rtos::inkboy_audio_delay(30);
    Ok(())
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_release() {
    inkboy_audio_amp(false);
    codec::release();
    i2s::release();
    let bus = BUS.swap(ptr::null_mut(), SeqCst);
    if !bus.is_null() && OWNED.swap(false, SeqCst) {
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
