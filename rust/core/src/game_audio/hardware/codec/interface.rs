use super::{Handle, is_open, ptr, read, write};
type Io = extern "C" fn(Handle, i32, i32, *mut u8, i32) -> i32;
#[repr(C)]
struct Control {
    open: usize,
    ready: extern "C" fn(Handle) -> bool,
    read: Io,
    write: Io,
    close: usize,
}
static CONTROL: Control = Control {
    open: 0,
    ready: is_open,
    read,
    write,
    close: 0,
};
crate::target_abi::layout!(Control, CODEC_CTRL_SIZE, CODEC_CTRL_ALIGN, ready => CODEC_CTRL_is_open,
    read => CODEC_CTRL_read_reg, write => CODEC_CTRL_write_reg,);
#[repr(C)]
pub(super) struct Codec {
    open: [usize; 2],
    pub(super) enable: extern "C" fn(*mut Codec, bool) -> i32,
    pub(super) format: extern "C" fn(*mut Codec, *mut Format) -> i32,
    pub(super) mute: extern "C" fn(*mut Codec, bool) -> i32,
    pub(super) volume: extern "C" fn(*mut Codec, f32) -> i32,
    unused: [usize; 6],
    pub(super) close: extern "C" fn(*mut Codec) -> i32,
}
crate::target_abi::layout!(Codec, CODEC_SIZE, CODEC_ALIGN, enable => CODEC_enable, format => CODEC_set_fs,
    mute => CODEC_mute, volume => CODEC_set_vol, close => CODEC_close,);
#[repr(C)]
pub(super) struct Options {
    ctrl: *const Control,
    gpio: Handle,
    mode: u32,
    pa: i16,
    reversed: bool,
    master: bool,
    mclk: bool,
    mic: bool,
    invert: [bool; 2],
    gain: [f32; 3],
    no_ref: bool,
    div: u16,
}
crate::target_abi::layout!(Options, CODEC_CFG_SIZE, CODEC_CFG_ALIGN, ctrl => CODEC_CFG_ctrl_if,
    mode => CODEC_CFG_codec_mode, pa => CODEC_CFG_pa_pin, mclk => CODEC_CFG_use_mclk,
    gain => CODEC_CFG_hw_gain, div => CODEC_CFG_mclk_div,);
pub(super) fn options() -> Options {
    Options {
        ctrl: &CONTROL,
        gpio: ptr::null_mut(),
        mode: 2,
        pa: -1,
        reversed: false,
        master: false,
        mclk: true,
        mic: false,
        invert: [false; 2],
        gain: [0., 0., 6.],
        no_ref: false,
        div: 0,
    }
}
#[repr(C)]
pub(super) struct Format {
    bits: u8,
    channels: u8,
    mask: u16,
    rate: u32,
    multiple: i32,
}
crate::target_abi::layout!(Format,CODEC_FORMAT_SIZE,CODEC_FORMAT_ALIGN,rate=>CODEC_FORMAT_sample_rate,);
pub(super) fn format(rate: u32) -> Format {
    Format {
        bits: 16,
        channels: 2,
        mask: 0,
        rate,
        multiple: 0,
    }
}
