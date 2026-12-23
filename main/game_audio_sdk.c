/* ESP-IDF and ES8311 hardware bridge derived from the pinned ws154 component. */
#include "game_audio.h"

#include <inttypes.h>
#include <stdlib.h>
#include <string.h>

#include "driver/gpio.h"
#include "driver/i2c_master.h"
#include "driver/i2s_std.h"
#include "esp_heap_caps.h"
#include "esp_log.h"
#include "freertos/FreeRTOS.h"
#include "freertos/queue.h"
#include "freertos/semphr.h"
#include "freertos/task.h"
#include "sdkconfig.h"
#include "game_audio_i2s_pm.h"
#include "vendor/esp_codec_dev/device/include/es8311_codec.h"
#include "vendor/esp_codec_dev/device/es8311/es8311_reg.h"

#define AUDIO_MCLK_MULTIPLE 256u
#define AUDIO_DMA_BYTES_PER_FRAME 4
/* The default ring; larger configured rings are cleared by repeated preloads. */
#define AUDIO_DMA_SILENCE_BYTES (6 * 256 * AUDIO_DMA_BYTES_PER_FRAME)

static const char *TAG = "game_audio";
static game_audio_config_t s_config = GAME_AUDIO_CONFIG_DEFAULT;

typedef struct {
    size_t count;
    size_t nonzero_count;
    uint32_t generation;
    int16_t samples[GAME_AUDIO_BLOCK_SAMPLES];
} audio_block_t;

typedef struct {
    audio_codec_ctrl_if_t iface;
    i2c_master_dev_handle_t device;
    bool failed;
} codec_control_t;

static codec_control_t s_control;
static const audio_codec_if_t *s_codec;
static i2c_master_bus_handle_t s_i2c_bus;
static bool s_i2c_bus_owned;
static i2s_chan_handle_t s_tx;
static QueueHandle_t s_queue;
static TaskHandle_t s_task;
static SemaphoreHandle_t s_worker_done;
/* Shutdown holds this across stop publication and notification. The worker
 * takes it before self-deleting after observing stop, keeping its handle live
 * until shutdown's final notification has returned. */
static SemaphoreHandle_t s_lifecycle_lock;
static portMUX_TYPE s_state_mux = portMUX_INITIALIZER_UNLOCKED;
static bool s_ready;
static bool s_amp_active;
static bool s_tx_enabled;
static uint8_t s_dma_silence[AUDIO_DMA_SILENCE_BYTES];

static esp_err_t set_pin(int pin, uint32_t level) { return pin < 0 ? ESP_OK : gpio_set_level(pin, level); }
static esp_err_t hold_dis_pin(int pin) { return pin < 0 ? ESP_OK : gpio_hold_dis(pin); }
static uint32_t rail_level(bool on) { return on != s_config.rail_active_low; }

static bool codec_control_open(const audio_codec_ctrl_if_t *interface)
{
    (void)interface;
    return s_control.device != NULL;
}

static int codec_read_reg(const audio_codec_ctrl_if_t *interface, int reg,
                          int reg_len, void *data, int len)
{
    (void)interface;
    if (reg_len != 1 || !s_control.device || !data || len <= 0) return ESP_FAIL;
    const uint8_t address = (uint8_t)reg;
    esp_err_t err = i2c_master_transmit_receive(s_control.device, &address, 1,
                                                data, len, 100);
    s_control.failed |= err != ESP_OK;
    return err;
}

static int codec_write_reg(const audio_codec_ctrl_if_t *interface, int reg,
                           int reg_len, void *data, int len)
{
    (void)interface;
    if (reg_len != 1 || len != 1 || !data || !s_control.device) return ESP_FAIL;
    uint8_t bytes[2] = {(uint8_t)reg, *(uint8_t *)data};
    esp_err_t err = i2c_master_transmit(s_control.device, bytes, sizeof(bytes), 100);
    s_control.failed |= err != ESP_OK;
    return err;
}

static void amp_set(bool enabled)
{
    if (s_amp_active == enabled) return;
    set_pin(s_config.amp, enabled ? 1 : 0);
    s_amp_active = enabled;
}


static void audio_release(void)
{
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
        if (s_i2c_bus_owned) (void)i2c_del_master_bus(s_i2c_bus);
        s_i2c_bus = NULL;
        s_i2c_bus_owned = false;
    }
    set_pin(s_config.rail, rail_level(false));
    s_ready = false;
}

/* es8311_start() also powers the ADC path, which InkBoy never uses. Line-out (13) and low-power
 * bits (0F/0E/00) were measured at -8 mA with unchanged loudness. */
const game_audio_es8311_reg_t game_audio_es8311_playback_regs[GAME_AUDIO_ES8311_PLAYBACK_REG_COUNT] = {
    {ES8311_SYSTEM_REG0F, 0x84},
    {ES8311_SYSTEM_REG0E, 0x66},       /* PDN_PGA | PDN_MOD | low-power bit */
    {ES8311_SYSTEM_REG0D, 0x31},       /* PDN_ADCBIASGEN | PDN_ADCVREFGEN; DAC VREF stays up */
    {ES8311_CLK_MANAGER_REG01, 0x35},  /* clear CLKADC_ON and ANACLKADC_ON */
    {ES8311_SYSTEM_REG13, 0x00},
    {ES8311_RESET_REG00, 0x84},
};

static bool codec_apply_playback_config(void)
{
    for (size_t i = 0; i < GAME_AUDIO_ES8311_PLAYBACK_REG_COUNT; ++i) {
        uint8_t value = game_audio_es8311_playback_regs[i].value;
        if (codec_write_reg(NULL, game_audio_es8311_playback_regs[i].reg, 1, &value, 1) != ESP_OK) return false;
    }
    return true;
}


static bool codec_init(unsigned sample_rate)
{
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
    if (err == ESP_OK) err = set_pin(rail, rail_level(false));
    if (err == ESP_OK && outputs.pin_bit_mask) err = gpio_config(&outputs);
    if (err == ESP_OK) err = hold_dis_pin(amp);
    if (err == ESP_OK) err = hold_dis_pin(rail);
    if (err != ESP_OK) goto fail;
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
    /* Arduino's Wire creates its bus on the same port before this runs; the bus is not ours to delete. */
    if (i2c_master_get_bus_handle(s_config.i2c_port, &s_i2c_bus) == ESP_OK) {
        s_i2c_bus_owned = false;
    } else {
        err = i2c_new_master_bus(&bus_cfg, &s_i2c_bus);
        if (err != ESP_OK) goto fail;
        s_i2c_bus_owned = true;
    }

    if (rail >= 0) {
        gpio_set_level(rail, rail_level(true));
        ESP_LOGI(TAG, "Audio rail enabled: GPIO %d = %" PRIu32 " (active %s)", rail, rail_level(true),
                 s_config.rail_active_low ? "low" : "high");
    }
    vTaskDelay(pdMS_TO_TICKS(30));

    i2s_chan_config_t channel_cfg = I2S_CHANNEL_DEFAULT_CONFIG(I2S_NUM_AUTO, I2S_ROLE_MASTER);
    channel_cfg.auto_clear = true;
    channel_cfg.dma_desc_num = s_config.dma_desc_count;
    channel_cfg.dma_frame_num = s_config.dma_frame_count;
    err = i2s_new_channel(&channel_cfg, &s_tx, NULL);
    if (err != ESP_OK) goto fail;

    i2s_std_config_t i2s_cfg = {
        .clk_cfg = {
            .sample_rate_hz = sample_rate,
            .clk_src = I2S_CLK_SRC_XTAL,
            .mclk_multiple = AUDIO_MCLK_MULTIPLE,
        },
        .slot_cfg = I2S_STD_PHILIPS_SLOT_DEFAULT_CONFIG(
            I2S_DATA_BIT_WIDTH_16BIT, I2S_SLOT_MODE_STEREO),
        .gpio_cfg = {
            .mclk = s_config.mclk,
            .bclk = s_config.bclk,
            .ws = s_config.ws,
            .dout = s_config.dout,
            .din = I2S_GPIO_UNUSED,
            .invert_flags = {.mclk_inv = false, .bclk_inv = false, .ws_inv = false},
        },
    };
    err = i2s_channel_init_std_mode(s_tx, &i2s_cfg);
    if (err != ESP_OK) goto fail;
    err = game_audio_i2s_allow_dfs(s_tx);
    if (err != ESP_OK) ESP_LOGW(TAG, "I2S keeps the 80 MHz floor (%s)", esp_err_to_name(err));
    err = i2s_channel_enable(s_tx);
    if (err != ESP_OK) goto fail;
    s_tx_enabled = true;

    i2c_device_config_t device_cfg = {
        .dev_addr_length = I2C_ADDR_BIT_LEN_7,
        .device_address = ES8311_CODEC_DEFAULT_ADDR >> 1,
        .scl_speed_hz = 100000,
    };
    err = i2c_master_bus_add_device(s_i2c_bus, &device_cfg, &s_control.device);
    if (err != ESP_OK) goto fail;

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
        err = ESP_FAIL;
        goto fail;
    }

    esp_codec_dev_sample_info_t format = {
        .bits_per_sample = 16,
        .channel = 2,
        .sample_rate = sample_rate,
    };
    if (s_codec->set_fs(s_codec, &format) != ESP_OK ||
        s_codec->enable(s_codec, true) != ESP_OK ||
        s_codec->set_vol(s_codec, s_config.volume_db) != ESP_OK ||
        s_codec->mute(s_codec, true) != ESP_OK || s_control.failed ||
        !codec_apply_playback_config()) {
        err = ESP_FAIL;
        goto fail;
    }
    return true;

fail:
    ESP_LOGW(TAG, "Audio hardware unavailable (%s); continuing silently", esp_err_to_name(err));
    audio_release();
    return false;
}

static bool apply_output_state(bool active)
{
    if (!s_codec) return false;
    /* Stop TX and preload silence through every DMA descriptor before resuming. */
    if (s_codec->mute(s_codec, true) != ESP_OK || s_control.failed) return false;
    if (s_tx_enabled) {
        if (i2s_channel_disable(s_tx) != ESP_OK) return false;
        s_tx_enabled = false;
    }
    if (active) {
        const size_t total = (size_t)s_config.dma_desc_count * s_config.dma_frame_count * AUDIO_DMA_BYTES_PER_FRAME;
        for (size_t done = 0; done < total;) {
            const size_t chunk = total - done < sizeof(s_dma_silence) ? total - done : sizeof(s_dma_silence);
            size_t bytes_loaded = 0;
            esp_err_t err = i2s_channel_preload_data(s_tx, s_dma_silence, chunk, &bytes_loaded);
            if (err != ESP_OK || bytes_loaded != chunk) {
                ESP_LOGW(TAG, "Could not clear I2S DMA (%u/%u bytes)",
                         (unsigned)(done + bytes_loaded), (unsigned)total);
                return false;
            }
            done += chunk;
        }
        if (i2s_channel_enable(s_tx) != ESP_OK) return false;
        s_tx_enabled = true;
    }
    if (active) {
        portENTER_CRITICAL(&s_state_mux);
        const float volume_db = s_config.volume_db;
        portEXIT_CRITICAL(&s_state_mux);
        if (s_codec->set_vol(s_codec, volume_db) != ESP_OK ||
            s_codec->mute(s_codec, false) != ESP_OK || s_control.failed) return false;
    }
    return true;
}

esp_err_t game_audio_configure(const game_audio_config_t *config)
{
    static const game_audio_config_t defaults = GAME_AUDIO_CONFIG_DEFAULT;
    if (!config) config = &defaults;
    if (!config->queue_blocks || config->dma_desc_count < 2 || !config->dma_frame_count || !config->task_stack)
        return ESP_ERR_INVALID_ARG;
    if (s_task || s_queue) return ESP_ERR_INVALID_STATE;
    portENTER_CRITICAL(&s_state_mux);
    s_config = *config;
    portEXIT_CRITICAL(&s_state_mux);
    return ESP_OK;
}

/* The worker's stack and the sample queue go to PSRAM when there is one: internal RAM is for the I2S
 * DMA buffers and, on a game, a Bluetooth gamepad. A task with its stack there must not write flash. */
static const uint32_t s_external_caps = MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT;
static const uint32_t s_internal_caps = MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT;

/* Rust owns the worker and submission state. These wrappers expose the
 * ESP-IDF queue, task, critical section, I2S and codec interfaces. */
extern void inkboy_audio_worker(void);
void inkboy_audio_lock(void) { portENTER_CRITICAL(&s_state_mux); }
void inkboy_audio_unlock(void) { portEXIT_CRITICAL(&s_state_mux); }
bool inkboy_audio_initialized(void) { return s_task || s_queue; }
unsigned inkboy_audio_crystal_hz(void) { return CONFIG_XTAL_FREQ * 1000000u; }
bool inkboy_audio_hw_ready(void) { return s_ready; }
bool inkboy_audio_tx_ready(void) { return s_tx != NULL; }
bool inkboy_audio_amp_ready(void) { return s_amp_active; }
void inkboy_audio_amp(bool enabled) { amp_set(enabled); }
void inkboy_audio_release(void) { audio_release(); }
bool inkboy_audio_codec_start(unsigned rate) { s_ready = codec_init(rate); return s_ready; }
bool inkboy_audio_output_state(bool active) { return apply_output_state(active); }
void inkboy_audio_mute(void) { if (s_codec) (void)s_codec->mute(s_codec, true); }
bool inkboy_audio_write(const int16_t *stereo, size_t samples)
{
    size_t written = 0;
    esp_err_t err = i2s_channel_write(s_tx, stereo, samples * 2 * sizeof(int16_t), &written, 50);
    return err == ESP_OK && written == samples * 4;
}
void game_audio_set_volume(float db)
{
    portENTER_CRITICAL(&s_state_mux); s_config.volume_db = db; portEXIT_CRITICAL(&s_state_mux);
}
esp_err_t inkboy_audio_create(void)
{
    s_queue = xQueueCreateWithCaps(s_config.queue_blocks, sizeof(audio_block_t), s_external_caps);
    if (!s_queue) s_queue = xQueueCreateWithCaps(s_config.queue_blocks, sizeof(audio_block_t), s_internal_caps);
    if (!s_queue) return ESP_ERR_NO_MEM;
    s_worker_done = xSemaphoreCreateBinary();
    s_lifecycle_lock = xSemaphoreCreateMutex();
    if (!s_worker_done || !s_lifecycle_lock) {
        vQueueDeleteWithCaps(s_queue); s_queue = NULL;
        if (s_worker_done) vSemaphoreDelete(s_worker_done);
        if (s_lifecycle_lock) vSemaphoreDelete(s_lifecycle_lock);
        s_worker_done = NULL; s_lifecycle_lock = NULL;
        return ESP_ERR_NO_MEM;
    }
    return ESP_OK;
}
static void audio_worker(void *unused)
{
    (void)unused;
    inkboy_audio_worker();
    xSemaphoreGive(s_worker_done);
    vTaskDeleteWithCaps(NULL);
}
bool inkboy_audio_spawn(void)
{
    const BaseType_t core = s_config.task_core < 0 ? tskNO_AFFINITY : s_config.task_core;
    BaseType_t created = xTaskCreatePinnedToCoreWithCaps(audio_worker, "game_audio", s_config.task_stack, NULL,
        s_config.task_priority, &s_task, core, s_external_caps);
    if (created != pdPASS) created = xTaskCreatePinnedToCoreWithCaps(audio_worker, "game_audio", s_config.task_stack, NULL,
        s_config.task_priority, &s_task, core, s_internal_caps);
    return created == pdPASS;
}
void inkboy_audio_cleanup(void)
{
    if (s_queue) { vQueueDeleteWithCaps(s_queue); s_queue = NULL; }
    s_task = NULL;
    if (s_worker_done) { vSemaphoreDelete(s_worker_done); s_worker_done = NULL; }
    if (s_lifecycle_lock) { vSemaphoreDelete(s_lifecycle_lock); s_lifecycle_lock = NULL; }
}
bool inkboy_audio_queue_ready(void) { return s_queue != NULL; }
bool inkboy_audio_task_ready(void) { return s_task != NULL; }
bool inkboy_audio_receive(audio_block_t *block) { return s_queue && xQueueReceive(s_queue, block, 0) == pdTRUE; }
bool inkboy_audio_send(const audio_block_t *block) { return s_queue && xQueueSend(s_queue, block, 0) == pdTRUE; }
void inkboy_audio_notify(void) { if (s_task) (void)xTaskNotifyGive(s_task); }
void inkboy_audio_wait(void) { (void)ulTaskNotifyTake(pdTRUE, portMAX_DELAY); }
void inkboy_audio_delay(unsigned ticks) { vTaskDelay(ticks); }
uint32_t inkboy_audio_ticks(void) { return xTaskGetTickCount(); }
void inkboy_audio_lifecycle_take(void) { xSemaphoreTake(s_lifecycle_lock, portMAX_DELAY); }
void inkboy_audio_lifecycle_give(void) { xSemaphoreGive(s_lifecycle_lock); }
void inkboy_audio_join(void) { if (s_task) (void)xSemaphoreTake(s_worker_done, portMAX_DELAY); }
