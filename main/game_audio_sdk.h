#pragma once
#include "game_audio.h"

typedef struct {
    size_t count;
    size_t nonzero_count;
    uint32_t generation;
    int16_t samples[GAME_AUDIO_BLOCK_SAMPLES];
} audio_block_t;

#ifdef ABI
#include "driver/i2s_std.h"
#include "es8311_codec.h"
TYPE(AUDIO_CONFIG, game_audio_config_t);
FIELD(AUDIO_CONFIG, game_audio_config_t, amp);
FIELD(AUDIO_CONFIG, game_audio_config_t, volume_db);
TYPE(CODEC, audio_codec_if_t);
FIELD(CODEC, audio_codec_if_t, enable);
FIELD(CODEC, audio_codec_if_t, set_fs);
FIELD(CODEC, audio_codec_if_t, mute);
FIELD(CODEC, audio_codec_if_t, set_vol);
FIELD(CODEC, audio_codec_if_t, close);
TYPE(CODEC_CTRL, audio_codec_ctrl_if_t);
FIELD(CODEC_CTRL, audio_codec_ctrl_if_t, is_open);
FIELD(CODEC_CTRL, audio_codec_ctrl_if_t, read_reg);
FIELD(CODEC_CTRL, audio_codec_ctrl_if_t, write_reg);
TYPE(CODEC_CFG, es8311_codec_cfg_t);
FIELD(CODEC_CFG, es8311_codec_cfg_t, ctrl_if);
FIELD(CODEC_CFG, es8311_codec_cfg_t, codec_mode);
FIELD(CODEC_CFG, es8311_codec_cfg_t, pa_pin);
FIELD(CODEC_CFG, es8311_codec_cfg_t, use_mclk);
FIELD(CODEC_CFG, es8311_codec_cfg_t, hw_gain);
FIELD(CODEC_CFG, es8311_codec_cfg_t, mclk_div);
TYPE(CODEC_FORMAT, esp_codec_dev_sample_info_t);
FIELD(CODEC_FORMAT, esp_codec_dev_sample_info_t, sample_rate);
_Static_assert(ES8311_CODEC_DEFAULT_ADDR == (0x18 << 1) && ESP_CODEC_DEV_WORK_MODE_DAC == 2,"codec defaults");
_Static_assert(WS154_I2S_MCLK == 14 && WS154_I2S_BCLK == 15 && WS154_I2S_LRCLK == 38 &&
               WS154_I2S_DOUT == 45 && WS154_I2C_SDA == 47 && WS154_I2C_SCL == 48 &&
               WS154_CODEC_RAIL == 42 && WS154_AMP_ENABLE == 46, "board audio pins");
CONSTANT(CONFIG_XTAL_FREQ);
TYPE(CHANNEL, i2s_chan_config_t);
FIELD(CHANNEL, i2s_chan_config_t, dma_desc_num);
FIELD(CHANNEL, i2s_chan_config_t, dma_frame_num);
FIELD(CHANNEL, i2s_chan_config_t, auto_clear);
TYPE(I2S_STD, i2s_std_config_t);
ABI(I2S_RATE,offsetof(i2s_std_config_t,clk_cfg.sample_rate_hz));
ABI(I2S_MCLK,offsetof(i2s_std_config_t,gpio_cfg.mclk));
ABI(I2S_BCLK,offsetof(i2s_std_config_t,gpio_cfg.bclk));
ABI(I2S_WS,offsetof(i2s_std_config_t,gpio_cfg.ws));
ABI(I2S_DOUT,offsetof(i2s_std_config_t,gpio_cfg.dout));
const i2s_chan_config_t channel_defaults __attribute__((section(".inkboy_channel"))) =
    I2S_CHANNEL_DEFAULT_CONFIG(I2S_NUM_AUTO,I2S_ROLE_MASTER);
const i2s_std_config_t i2s_defaults __attribute__((section(".inkboy_i2s_std"))) = {
    .clk_cfg = {.clk_src = I2S_CLK_SRC_XTAL, .mclk_multiple = 256},
    .slot_cfg = I2S_STD_PHILIPS_SLOT_DEFAULT_CONFIG(I2S_DATA_BIT_WIDTH_16BIT, I2S_SLOT_MODE_STEREO),
    .gpio_cfg = {.din = I2S_GPIO_UNUSED},
};
#endif
