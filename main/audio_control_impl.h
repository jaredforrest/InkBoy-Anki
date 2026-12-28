#pragma once

static esp_err_t set_pin(int pin, uint32_t level) {
    return pin < 0 ? ESP_OK : gpio_set_level(pin, level);
}
static esp_err_t hold_dis_pin(int pin) { return pin < 0 ? ESP_OK : gpio_hold_dis(pin); }
static uint32_t rail_level(bool on) { return on != s_config.rail_active_low; }

static bool codec_control_open(const audio_codec_ctrl_if_t *interface) {
    (void)interface;
    return s_control.device != NULL;
}

static int codec_read_reg(const audio_codec_ctrl_if_t *interface, int reg, int reg_len, void *data,
                          int len) {
    (void)interface;
    if (reg_len != 1 || !s_control.device || !data || len <= 0)
        return ESP_FAIL;
    const uint8_t address = (uint8_t)reg;
    esp_err_t err = i2c_master_transmit_receive(s_control.device, &address, 1, data, len, 100);
    s_control.failed |= err != ESP_OK;
    return err;
}

static int codec_write_reg(const audio_codec_ctrl_if_t *interface, int reg, int reg_len, void *data,
                           int len) {
    (void)interface;
    if (reg_len != 1 || len != 1 || !data || !s_control.device)
        return ESP_FAIL;
    uint8_t bytes[2] = {(uint8_t)reg, *(uint8_t *)data};
    esp_err_t err = i2c_master_transmit(s_control.device, bytes, sizeof(bytes), 100);
    s_control.failed |= err != ESP_OK;
    return err;
}

static void amp_set(bool enabled) {
    if (s_amp_active == enabled)
        return;
    set_pin(s_config.amp, enabled ? 1 : 0);
    s_amp_active = enabled;
}

static void audio_release(void) {
    amp_set(false);
    if (s_codec) {
        (void)s_codec->mute(s_codec, true);
        (void)s_codec->enable(s_codec, false);
        (void)s_codec->close(s_codec);
        free((void *)s_codec);
        s_codec = NULL;
    }
    if (s_control.device) {
        i2c_master_bus_rm_device(s_control.device);
        s_control.device = NULL;
    }
    if (s_tx && s_tx_enabled) {
        (void)i2s_channel_disable(s_tx);
        s_tx_enabled = false;
    }
    if (s_tx) {
        (void)i2s_del_channel(s_tx);
        s_tx = NULL;
    }
    if (s_i2c_bus) {
        if (s_i2c_bus_owned)
            (void)i2c_del_master_bus(s_i2c_bus);
        s_i2c_bus = NULL;
        s_i2c_bus_owned = false;
    }
    set_pin(s_config.rail, rail_level(false));
    s_ready = false;
}

/* es8311_start() also powers the ADC path, which InkBoy never uses. Line-out (13) and low-power
 * bits (0F/0E/00) were measured at -8 mA with unchanged loudness. */
const game_audio_es8311_reg_t
    game_audio_es8311_playback_regs[GAME_AUDIO_ES8311_PLAYBACK_REG_COUNT] = {
        {ES8311_SYSTEM_REG0F, 0x84},
        {ES8311_SYSTEM_REG0E, 0x66},      /* PDN_PGA | PDN_MOD | low-power bit */
        {ES8311_SYSTEM_REG0D, 0x31},      /* PDN_ADCBIASGEN | PDN_ADCVREFGEN; DAC VREF stays up */
        {ES8311_CLK_MANAGER_REG01, 0x35}, /* clear CLKADC_ON and ANACLKADC_ON */
        {ES8311_SYSTEM_REG13, 0x00},
        {ES8311_RESET_REG00, 0x84},
};

static bool codec_apply_playback_config(void) {
    for (size_t i = 0; i < GAME_AUDIO_ES8311_PLAYBACK_REG_COUNT; ++i) {
        uint8_t value = game_audio_es8311_playback_regs[i].value;
        if (codec_write_reg(NULL, game_audio_es8311_playback_regs[i].reg, 1, &value, 1) != ESP_OK)
            return false;
    }
    return true;
}

static bool apply_output_state(bool active) {
    if (!s_codec)
        return false;
    /* Stop TX and preload silence through every DMA descriptor before resuming. */
    if (s_codec->mute(s_codec, true) != ESP_OK || s_control.failed)
        return false;
    if (s_tx_enabled) {
        if (i2s_channel_disable(s_tx) != ESP_OK)
            return false;
        s_tx_enabled = false;
    }
    if (active) {
        const size_t total =
            (size_t)s_config.dma_desc_count * s_config.dma_frame_count * AUDIO_DMA_BYTES_PER_FRAME;
        for (size_t done = 0; done < total;) {
            const size_t chunk =
                total - done < sizeof(s_dma_silence) ? total - done : sizeof(s_dma_silence);
            size_t bytes_loaded = 0;
            esp_err_t err = i2s_channel_preload_data(s_tx, s_dma_silence, chunk, &bytes_loaded);
            if (err != ESP_OK || bytes_loaded != chunk) {
                ESP_LOGW(TAG, "Could not clear I2S DMA (%u/%u bytes)",
                         (unsigned)(done + bytes_loaded), (unsigned)total);
                return false;
            }
            done += chunk;
        }
        if (i2s_channel_enable(s_tx) != ESP_OK)
            return false;
        s_tx_enabled = true;
    }
    if (active) {
        portENTER_CRITICAL(&s_state_mux);
        const float volume_db = s_config.volume_db;
        portEXIT_CRITICAL(&s_state_mux);
        if (s_codec->set_vol(s_codec, volume_db) != ESP_OK ||
            s_codec->mute(s_codec, false) != ESP_OK || s_control.failed)
            return false;
    }
    return true;
}
