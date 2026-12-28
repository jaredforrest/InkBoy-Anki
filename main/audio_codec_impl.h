#pragma once

static esp_err_t codec_prepare_power(void) {
    const int rail = s_config.rail, amp = s_config.amp;
    gpio_config_t outputs = {
        .pin_bit_mask = (rail < 0 ? 0 : 1ULL << rail) | (amp < 0 ? 0 : 1ULL << amp),
        .mode = GPIO_MODE_OUTPUT,
        .pull_up_en = GPIO_PULLUP_DISABLE,
        .pull_down_en = GPIO_PULLDOWN_DISABLE,
        .intr_type = GPIO_INTR_DISABLE,
    };
    /* Preload inactive levels before enabling outputs or releasing sleep holds. */
    esp_err_t err = set_pin(amp, 0);
    if (err == ESP_OK)
        err = set_pin(rail, rail_level(false));
    if (err == ESP_OK && outputs.pin_bit_mask)
        err = gpio_config(&outputs);
    if (err == ESP_OK)
        err = hold_dis_pin(amp);
    if (err == ESP_OK)
        err = hold_dis_pin(rail);
    if (err != ESP_OK)
        return err;
    set_pin(amp, 0);
    s_amp_active = false;
    set_pin(rail, rail_level(false));

    i2c_master_bus_config_t bus_cfg = {
        .i2c_port = s_config.i2c_port,
        .sda_io_num = s_config.sda,
        .scl_io_num = s_config.scl,
        .clk_source = I2C_CLK_SRC_DEFAULT,
        .glitch_ignore_cnt = 7,
        .flags.enable_internal_pullup = true,
    };
    /* Arduino's Wire creates its bus on the same port before this runs; the bus is not ours to
     * delete. */
    if (i2c_master_get_bus_handle(s_config.i2c_port, &s_i2c_bus) == ESP_OK) {
        s_i2c_bus_owned = false;
    } else {
        err = i2c_new_master_bus(&bus_cfg, &s_i2c_bus);
        if (err != ESP_OK)
            return err;
        s_i2c_bus_owned = true;
    }

    if (rail >= 0) {
        gpio_set_level(rail, rail_level(true));
        ESP_LOGI(TAG, "Audio rail enabled: GPIO %d = %" PRIu32 " (active %s)", rail,
                 rail_level(true), s_config.rail_active_low ? "low" : "high");
    }
    vTaskDelay(pdMS_TO_TICKS(30));
    return ESP_OK;
}
static esp_err_t codec_start_channel(unsigned sample_rate) {
    i2s_chan_config_t channel_cfg = I2S_CHANNEL_DEFAULT_CONFIG(I2S_NUM_AUTO, I2S_ROLE_MASTER);
    channel_cfg.auto_clear = true;
    channel_cfg.dma_desc_num = s_config.dma_desc_count;
    channel_cfg.dma_frame_num = s_config.dma_frame_count;
    esp_err_t err = i2s_new_channel(&channel_cfg, &s_tx, NULL);
    if (err != ESP_OK)
        return err;

    i2s_std_config_t i2s_cfg = {
        .clk_cfg =
            {
                .sample_rate_hz = sample_rate,
                .clk_src = I2S_CLK_SRC_XTAL,
                .mclk_multiple = AUDIO_MCLK_MULTIPLE,
            },
        .slot_cfg =
            I2S_STD_PHILIPS_SLOT_DEFAULT_CONFIG(I2S_DATA_BIT_WIDTH_16BIT, I2S_SLOT_MODE_STEREO),
        .gpio_cfg =
            {
                .mclk = s_config.mclk,
                .bclk = s_config.bclk,
                .ws = s_config.ws,
                .dout = s_config.dout,
                .din = I2S_GPIO_UNUSED,
                .invert_flags = {.mclk_inv = false, .bclk_inv = false, .ws_inv = false},
            },
    };
    err = i2s_channel_init_std_mode(s_tx, &i2s_cfg);
    if (err != ESP_OK)
        return err;
    err = game_audio_i2s_allow_dfs(s_tx);
    if (err != ESP_OK)
        ESP_LOGW(TAG, "I2S keeps the 80 MHz floor (%s)", esp_err_to_name(err));
    err = i2s_channel_enable(s_tx);
    if (err != ESP_OK)
        return err;
    s_tx_enabled = true;
    return ESP_OK;
}
static esp_err_t codec_start_device(unsigned sample_rate) {
    i2c_device_config_t device_cfg = {
        .dev_addr_length = I2C_ADDR_BIT_LEN_7,
        .device_address = ES8311_CODEC_DEFAULT_ADDR >> 1,
        .scl_speed_hz = 100000,
    };
    esp_err_t err = i2c_master_bus_add_device(s_i2c_bus, &device_cfg, &s_control.device);
    if (err != ESP_OK)
        return err;

    s_control.iface.is_open = codec_control_open;
    s_control.iface.read_reg = codec_read_reg;
    s_control.iface.write_reg = codec_write_reg;
    s_control.failed = false;
    es8311_codec_cfg_t codec_cfg = {
        .ctrl_if = &s_control.iface,
        .codec_mode = ESP_CODEC_DEV_WORK_MODE_DAC,
        .pa_pin = -1, /* The amplifier is sequenced explicitly through config.amp. */
        .use_mclk = true,
        .hw_gain.pa_gain = 6,
    };
    s_codec = es8311_codec_new(&codec_cfg);
    if (!s_codec || s_control.failed) {
        return ESP_FAIL;
    }

    esp_codec_dev_sample_info_t format = {
        .bits_per_sample = 16,
        .channel = 2,
        .sample_rate = sample_rate,
    };
    if (s_codec->set_fs(s_codec, &format) != ESP_OK || s_codec->enable(s_codec, true) != ESP_OK ||
        s_codec->set_vol(s_codec, s_config.volume_db) != ESP_OK ||
        s_codec->mute(s_codec, true) != ESP_OK || s_control.failed ||
        !codec_apply_playback_config()) {
        return ESP_FAIL;
    }
    return ESP_OK;
}
static bool codec_init(unsigned sample_rate) {
    esp_err_t err = codec_prepare_power();
    if (err == ESP_OK)
        err = codec_start_channel(sample_rate);
    if (err == ESP_OK)
        err = codec_start_device(sample_rate);
    if (err == ESP_OK)
        return true;
    ESP_LOGW(TAG, "Audio hardware unavailable (%s); continuing silently", esp_err_to_name(err));
    audio_release();
    return false;
}
