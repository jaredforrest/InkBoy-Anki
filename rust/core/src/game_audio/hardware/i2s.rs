//! Preserve SDK defaults for clocks, slot widths and DMA channels.
#[cfg(target_arch = "xtensa")]
use crate::target_abi::sdk::{
    CHANNEL_ALIGN, CHANNEL_DEFAULTS, CHANNEL_SIZE, CHANNEL_auto_clear, CHANNEL_dma_desc_num,
    CHANNEL_dma_frame_num, I2S_BCLK, I2S_DOUT, I2S_MCLK, I2S_RATE, I2S_STD_ALIGN, I2S_STD_DEFAULTS,
    I2S_STD_SIZE, I2S_WS,
};
use super::{
    AtomicBool, AtomicPtr, Config, Handle, SeqCst, c_char, c_void, check, codec, config,
    esp_err_to_name, ptr,
};
static TX: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ENABLED: AtomicBool = AtomicBool::new(false);
static SILENCE: [u8; 6144] = [0; 6144];
unsafe extern "C" {
    fn i2s_new_channel(config: *const u8, tx: *mut Handle, rx: *mut Handle) -> i32;
    fn i2s_channel_init_std_mode(tx: Handle, config: *const u8) -> i32;
    fn i2s_channel_enable(tx: Handle) -> i32;
    fn i2s_channel_disable(tx: Handle) -> i32;
    fn i2s_del_channel(tx: Handle) -> i32;
    fn i2s_channel_preload_data(
        tx: Handle,
        bytes: *const u8,
        len: usize,
        loaded: *mut usize,
    ) -> i32;
    fn i2s_channel_write(
        tx: Handle,
        bytes: *const i16,
        len: usize,
        written: *mut usize,
        timeout: u32,
    ) -> i32;
    fn game_audio_i2s_allow_dfs(tx: Handle) -> i32;
}
#[repr(C, align(4))]
struct Buffer<const N: usize>([u8; N]);
impl<const N: usize> Buffer<N> {
    fn set(&mut self, offset: usize, value: u32) {
        self.0[offset..offset + 4].copy_from_slice(&value.to_ne_bytes());
    }
}
#[cfg(target_arch = "xtensa")]
fn channel(cfg: Config) -> Buffer<CHANNEL_SIZE> {
    const {
        assert!(CHANNEL_ALIGN == 4 && I2S_STD_ALIGN == 4);
    }
    let mut data = Buffer(CHANNEL_DEFAULTS);
    data.set(CHANNEL_dma_desc_num, cfg.dma);
    data.set(CHANNEL_dma_frame_num, cfg.frames);
    data.0[CHANNEL_auto_clear] = 1;
    data
}
#[cfg(target_arch = "xtensa")]
fn standard(cfg: Config, rate: u32) -> Buffer<I2S_STD_SIZE> {
    let mut data = Buffer(I2S_STD_DEFAULTS);
    data.set(I2S_RATE, rate);
    for (offset, pin) in [I2S_MCLK, I2S_BCLK, I2S_WS, I2S_DOUT]
        .into_iter()
        .zip(cfg.i2s)
    {
        data.set(offset, pin as u32);
    }
    data
}
#[cfg(not(target_arch = "xtensa"))]
fn channel(cfg: Config) -> Buffer<20> {
    let mut data = Buffer([0; 20]);
    data.set(0, u32::MAX);
    data.set(8, cfg.dma);
    data.set(12, cfg.frames);
    data.0[16] = 1;
    data
}
#[cfg(not(target_arch = "xtensa"))]
fn standard(cfg: Config, rate: u32) -> Buffer<44> {
    let mut data = Buffer([0; 44]);
    let [m, b, w, d] = cfg.i2s;
    for (i, v) in [
        rate,
        2,
        256,
        16,
        2,
        m as u32,
        b as u32,
        w as u32,
        d as u32,
        u32::MAX,
    ]
    .into_iter()
    .enumerate()
    {
        data.set(i * 4, v);
    }
    data
}
pub(super) fn start(cfg: Config, rate: u32) -> Result<(), i32> {
    let mut tx = ptr::null_mut();
    // SAFETY: Channel and mode buffers live through their SDK calls. Only TX is requested and saved for cleanup.
    unsafe {
        check(i2s_new_channel(
            channel(cfg).0.as_ptr(),
            &mut tx,
            ptr::null_mut(),
        ))?;
        TX.store(tx, SeqCst);
        check(i2s_channel_init_std_mode(
            tx,
            standard(cfg, rate).0.as_ptr(),
        ))?;
        let error = game_audio_i2s_allow_dfs(tx);
        if error != 0 {
            log!(
                b'W',
                c"I2S keeps the 80 MHz floor (%s)",
                esp_err_to_name(error)
            );
        }
        check(i2s_channel_enable(tx))?;
    }
    ENABLED.store(true, SeqCst);
    Ok(())
}
pub(super) fn release() {
    let tx = TX.swap(ptr::null_mut(), SeqCst);
    if !tx.is_null() {
        // SAFETY: The worker took the sole TX handle and disables an enabled channel before deleting it.
        unsafe {
            if ENABLED.swap(false, SeqCst) {
                i2s_channel_disable(tx);
            }
            i2s_del_channel(tx);
        }
    }
}
fn clear(tx: Handle) -> bool {
    let cfg = config();
    let Some(total) = (cfg.dma as usize)
        .checked_mul(cfg.frames as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return false;
    };
    let mut done = 0;
    while done < total {
        let n = (total - done).min(SILENCE.len());
        let mut loaded = 0;
        // SAFETY: The disabled channel consumes at most SILENCE.len() bytes with a writable byte-count output.
        if unsafe { i2s_channel_preload_data(tx, SILENCE.as_ptr(), n, &mut loaded) } != 0
            || loaded != n
        {
            log!(
                b'W',
                c"Could not clear I2S DMA (%u/%u bytes)",
                (done + loaded) as u32,
                total as u32
            );
            return false;
        }
        done += n;
    }
    true
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_output_state(active: bool) -> bool {
    if !codec::mute() {
        return false;
    }
    let tx = TX.load(SeqCst);
    if ENABLED.load(SeqCst) {
        // SAFETY: ENABLED is set only after successful activation of the worker-owned TX handle.
        if unsafe { i2s_channel_disable(tx) } != 0 {
            return false;
        }
        ENABLED.store(false, SeqCst);
    }
    if !active {
        return true;
    }
    // SAFETY: The live channel is disabled and successfully preloaded before reactivation.
    if !clear(tx) || unsafe { i2s_channel_enable(tx) } != 0 {
        return false;
    }
    ENABLED.store(true, SeqCst);
    codec::unmute(config().volume)
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_tx_ready() -> bool {
    !TX.load(SeqCst).is_null()
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_write(stereo: *const i16, samples: usize) -> bool {
    let mut written = 0;
    // SAFETY: The worker holds the stereo buffer with two initialized i16 values per bounded sample frame.
    unsafe {
        i2s_channel_write(TX.load(SeqCst), stereo, samples * 4, &mut written, 50) == 0
            && written == samples * 4
    }
}
