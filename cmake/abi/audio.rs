//! Codec and I2S bindings. Ask the SDK for the slot defaults rather than
//! reproducing its bitfields in the target Rust implementation.
use super::Probe;
pub(super) fn inspect(p: &mut Probe) {
    p.includes("driver/i2s_std es8311_codec");
    p.layout("AUDIO_CONFIG", "game_audio_config_t", "amp volume_db");
    p.layout(
        "CODEC",
        "audio_codec_if_t",
        "enable set_fs mute set_vol close",
    );
    p.layout(
        "CODEC_CTRL",
        "audio_codec_ctrl_if_t",
        "is_open read_reg write_reg",
    );
    p.layout(
        "CODEC_CFG",
        "es8311_codec_cfg_t",
        "ctrl_if codec_mode pa_pin use_mclk hw_gain mclk_div",
    );
    p.layout("CODEC_FORMAT", "esp_codec_dev_sample_info_t", "sample_rate");
    for (name, value) in [
        ("ES8311_CODEC_DEFAULT_ADDR", 0x18 << 1),
        ("ESP_CODEC_DEV_WORK_MODE_DAC", 2),
        ("WS154_I2S_MCLK", 14),
        ("WS154_I2S_BCLK", 15),
        ("WS154_I2S_LRCLK", 38),
        ("WS154_I2S_DOUT", 45),
        ("WS154_I2C_SDA", 47),
        ("WS154_I2C_SCL", 48),
        ("WS154_CODEC_RAIL", 42),
        ("WS154_AMP_ENABLE", 46),
    ] {
        p.emit("VALUE_IS", &format!("{name}, {value}"));
    }
    p.constants("CONFIG_XTAL_FREQ");
    p.layout(
        "CHANNEL",
        "i2s_chan_config_t",
        "dma_desc_num dma_frame_num auto_clear",
    );
    p.layout("I2S_STD", "i2s_std_config_t", "");
    for (symbol, path) in [
        ("RATE", "clk_cfg.sample_rate_hz"),
        ("MCLK", "gpio_cfg.mclk"),
        ("BCLK", "gpio_cfg.bclk"),
        ("WS", "gpio_cfg.ws"),
        ("DOUT", "gpio_cfg.dout"),
    ] {
        p.emit(
            "NAMED_OFFSET",
            &format!("I2S_{symbol}, i2s_std_config_t, {path}"),
        );
    }
    defaults(p);
}
fn defaults(p: &mut Probe) {
    p.emit(
        "SDK_DEFAULT",
        "channel, i2s_chan_config_t, I2S_CHANNEL_DEFAULT_CONFIG(I2S_NUM_AUTO, I2S_ROLE_MASTER)",
    );
    let fields = [
        ("clk_cfg.clk_src", "I2S_CLK_SRC_XTAL"),
        ("clk_cfg.mclk_multiple", "256"),
        (
            "slot_cfg",
            "I2S_STD_PHILIPS_SLOT_DEFAULT_CONFIG(I2S_DATA_BIT_WIDTH_16BIT, I2S_SLOT_MODE_STEREO)",
        ),
        ("gpio_cfg.din", "I2S_GPIO_UNUSED"),
    ]
    .map(|(field, value)| format!(".{field} = {value}"));
    p.emit(
        "SDK_FIELDS",
        &format!("i2s_std, i2s_std_config_t, {}", fields.join(", ")),
    );
}
