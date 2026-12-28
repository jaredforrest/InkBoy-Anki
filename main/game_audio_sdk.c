/* ESP-IDF and ES8311 hardware bridge derived from the pinned ws154 component. */
#include "game_audio.h"
#include "game_audio_sdk.h"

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

#include "audio_control_impl.h"
#include "audio_codec_impl.h"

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
