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
    // SAFETY: The driver provides n writable bytes and the register byte lives through the synchronous read.
    remember(unsafe { i2c_master_transmit_receive(dev, &(reg as u8), 1, data, n as usize, 100) })
}
extern "C" fn write(_: Handle, reg: i32, width: i32, data: *mut u8, n: i32) -> i32 {
    let dev = DEVICE.load(SeqCst);
    if width != 1 || dev.is_null() || data.is_null() || n != 1 {
        return -1;
    }
    // SAFETY: The checked one-byte write callback supplies a readable byte for this register.
    let pair = [reg as u8, unsafe { *data }];
    // SAFETY: The registered device remains live as the blocking transfer reads both bytes of pair.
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
    // SAFETY: Power established the bus. spec and the device output last through registration.
    check(unsafe { i2c_master_bus_add_device(BUS.load(SeqCst), &spec, &mut dev) })?;
    DEVICE.store(dev, SeqCst);
    FAILED.store(false, SeqCst);
    // SAFETY: The constructor consumes the configuration synchronously and retains static control callbacks.
    let codec = unsafe { es8311_codec_new(&mut options()) };
    CODEC.store(codec, SeqCst);
    if codec.is_null() || FAILED.load(SeqCst) {
        return Err(-1);
    }
    // SAFETY: Successful construction yields a live codec with its operations table at the start.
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
        // SAFETY: The slot transferred sole ownership. Close while the device is live, then free the allocation once.
        unsafe {
            ((*codec).mute)(codec, true);
            ((*codec).enable)(codec, false);
            ((*codec).close)(codec);
            free(codec.cast());
        }
    }
    let device = DEVICE.swap(ptr::null_mut(), SeqCst);
    if !device.is_null() {
        // SAFETY: The codec is closed and this device was taken from its registration slot exactly once.
        unsafe {
            i2c_master_bus_rm_device(device);
        }
    }
}
pub(super) fn mute() -> bool {
    let codec = CODEC.load(SeqCst);
    // SAFETY: Worker ownership keeps the non-null codec live throughout the mute callback.
    !codec.is_null() && unsafe { ((*codec).mute)(codec, true) == 0 } && !FAILED.load(SeqCst)
}
pub(super) fn unmute(db: f32) -> bool {
    let codec = CODEC.load(SeqCst);
    !codec.is_null()
        // SAFETY: The worker owns the codec across both calls and neither callback releases it.
        && unsafe { ((*codec).volume)(codec, db) == 0 && ((*codec).mute)(codec, false) == 0 }
        && !FAILED.load(SeqCst)
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_mute() {
    mute();
}
