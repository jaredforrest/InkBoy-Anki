use super::{AtomicBool, AtomicPtr, BUS, Config, Handle, SeqCst, c_void, check, ptr};
use crate::i2c::Device;
mod interface;
use interface::{Codec, Options, format, options};
static DEVICE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static CODEC: AtomicPtr<Codec> = AtomicPtr::new(ptr::null_mut());
static FAILED: AtomicBool = AtomicBool::new(false);
unsafe extern "C" {
    fn i2c_master_bus_add_device(bus: Handle, cfg: *const Device, out: *mut Handle) -> i32;
    fn i2c_master_bus_rm_device(dev: Handle) -> i32;
    fn i2c_master_transmit(dev: Handle, data: *const u8, len: usize, ms: i32) -> i32;
    fn i2c_master_transmit_receive(
        dev: Handle,
        data: *const u8,
        len: usize,
        out: *mut u8,
        n: usize,
        ms: i32,
    ) -> i32;
    fn es8311_codec_new(cfg: *mut Options) -> *mut Codec;
    fn free(p: Handle);
}
extern "C" fn is_open(_: Handle) -> bool {
    !DEVICE.load(SeqCst).is_null()
}
fn remember(err: i32) -> i32 {
    if err != 0 {
        FAILED.store(true, SeqCst);
    }
    err
}
extern "C" fn read(_: Handle, reg: i32, width: i32, data: *mut u8, n: i32) -> i32 {
    let dev = DEVICE.load(SeqCst);
    if width != 1 || dev.is_null() || data.is_null() || n <= 0 {
        return -1;
    }
    remember(unsafe { i2c_master_transmit_receive(dev, &(reg as u8), 1, data, n as usize, 100) })
}
extern "C" fn write(_: Handle, reg: i32, width: i32, data: *mut u8, n: i32) -> i32 {
    let dev = DEVICE.load(SeqCst);
    if width != 1 || dev.is_null() || data.is_null() || n != 1 {
        return -1;
    }
    let pair = [reg as u8, unsafe { *data }];
    remember(unsafe { i2c_master_transmit(dev, pair.as_ptr(), 2, 100) })
}
// Disable the unused ADC path after enable, preserving the DAC reference.
#[unsafe(no_mangle)]
static game_audio_es8311_playback_regs: [[u8; 2]; 6] = [
    [15, 0x84],
    [14, 0x66],
    [13, 0x31],
    [1, 0x35],
    [19, 0],
    [0, 0x84],
];
pub(super) fn start(cfg: Config, rate: u32) -> Result<(), i32> {
    let mut dev = ptr::null_mut();
    let spec = Device::seven_bit(0x18, 100_000);
    check(unsafe { i2c_master_bus_add_device(BUS.load(SeqCst), &spec, &mut dev) })?;
    DEVICE.store(dev, SeqCst);
    FAILED.store(false, SeqCst);
    let codec = unsafe { es8311_codec_new(&mut options()) };
    CODEC.store(codec, SeqCst);
    if codec.is_null() || FAILED.load(SeqCst) {
        return Err(-1);
    }
    let ops = unsafe { &*codec };
    check((ops.format)(codec, &mut format(rate)))?;
    check((ops.enable)(codec, true))?;
    check((ops.volume)(codec, cfg.volume))?;
    if !mute() {
        return Err(-1);
    }
    for [reg, mut value] in game_audio_es8311_playback_regs {
        check(write(ptr::null_mut(), reg.into(), 1, &mut value, 1))?;
    }
    Ok(())
}
pub(super) fn release() {
    let codec = CODEC.swap(ptr::null_mut(), SeqCst);
    if !codec.is_null() {
        unsafe {
            ((*codec).mute)(codec, true);
            ((*codec).enable)(codec, false);
            ((*codec).close)(codec);
            free(codec.cast());
        }
    }
    let device = DEVICE.swap(ptr::null_mut(), SeqCst);
    if !device.is_null() {
        unsafe {
            i2c_master_bus_rm_device(device);
        }
    }
}
pub(super) fn mute() -> bool {
    let codec = CODEC.load(SeqCst);
    !codec.is_null() && unsafe { ((*codec).mute)(codec, true) == 0 } && !FAILED.load(SeqCst)
}
pub(super) fn unmute(db: f32) -> bool {
    let codec = CODEC.load(SeqCst);
    !codec.is_null()
        && unsafe { ((*codec).volume)(codec, db) == 0 && ((*codec).mute)(codec, false) == 0 }
        && !FAILED.load(SeqCst)
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_mute() {
    mute();
}
