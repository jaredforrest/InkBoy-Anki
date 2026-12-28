#include "game_session.h"
#include "display_config.h"
#include "fast_display.h"
#include "game_audio.h"
#include "display_preset.h"
#include "game_storage.h"
#include "save_ui.h"
#include "game_video.h"
#include "game_view.h"
#include "gb_emulator.h"
#include "gray_recovery.h"
#include "gray_settings_ui.h"
#include "input.h"
#include "latest_frame.h"
#include "orientation.h"
#include "menu.h"
#include "player_fps.h"
#include "screen.h"
#include "screen_draw.h"
#include "video_ui.h"
#include "esp_heap_caps.h"
#ifdef ESP_PLATFORM
#include "esp_attr.h"
#define GAME_CATALOG_RAM EXT_RAM_BSS_ATTR
#else
#define GAME_CATALOG_RAM
#endif
#include "esp_log.h"
#include "esp_memory_utils.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "freertos/semphr.h"
#include <inttypes.h>
#include <stdatomic.h>
#include <string.h>

_Static_assert(GAME_VIEW_PACKED_ROW == GB_PACKED_ROW, "game_view scales the emulator's packed rows");
_Static_assert(GB_PACKED_BYTES == GRAY_RECOVERY_BYTES, "recovery works on the emulator's packed image");

static const char *TAG = "player";
static latest_frame_t completed_frame;
static _Atomic bool publish_completed;
static game_entry_t current_game;
/* ROM names are only visited in the menu; keep the 16 KB catalog out of
 * scarce internal RAM, which Wi-Fi and the 30 fps display both need. */
static GAME_CATALOG_RAM game_entry_t games[GAME_CATALOG_MAX];
static uint8_t *current_rom;
static bool game_ready, state_dirty;
static size_t current_rom_size;
static uint32_t current_rom_crc;
static uint8_t *suspended_state;
static size_t suspended_size;
static SemaphoreHandle_t core_lock;
static _Atomic bool paused = true;
static TaskHandle_t emulator_task;
static SemaphoreHandle_t emulator_task_lock;
static uint32_t emulated_frames;
#ifdef INKBOY_PHYSICAL_TEST
static _Atomic int64_t physical_test_until;
static _Atomic unsigned physical_test_frame;
#endif
static size_t save_size;
/* The writer owns this buffer while a save is in flight.  The emulator task
 * only touches it while holding core_lock, then SD I/O runs without that lock. */
static uint8_t *save_worker_buffer;
static size_t save_worker_size;
static bool save_worker_pending;
static SemaphoreHandle_t save_worker_lock;
static TaskHandle_t save_worker_task;
static uint32_t save_worker_issued, save_worker_completed;
static bool save_worker_requested;
static esp_err_t save_worker_result;
/* The display's next sampling time; 0 (unknown) makes the emulator render every frame. */
static _Atomic int64_t display_deadline;
/* Covers tick-rounded pacing wakes and planner-worker preemption on core 1. */
#define RENDER_MARGIN_US 2000

static gray_recovery_t *recovery;

/* The handle is protected through notification and cleared before self-delete,
 * so an asynchronous screen error can safely wake a paused worker. */
void game_session_wake(void)
{
    if (!emulator_task_lock) return;
    xSemaphoreTake(emulator_task_lock, portMAX_DELAY);
    if (emulator_task) (void)xTaskNotifyGive(emulator_task);
    xSemaphoreGive(emulator_task_lock);
}

static void set_paused(bool value)
{
    atomic_store(&paused, value);
    game_session_wake();
}

static void emulator_exit(void)
{
    xSemaphoreTake(emulator_task_lock, portMAX_DELAY);
    if (emulator_task == xTaskGetCurrentTaskHandle()) emulator_task = NULL;
    xSemaphoreGive(emulator_task_lock);
    vTaskDelete(NULL);
}

static unsigned convert_image(gb_video_t *v, const uint8_t *p, uint8_t *out)
{
    const display_config_t config = display_config_get();
    if (config.border == BORDER_FILL) {
        const uint8_t *scaled = game_view_scale(p);
        if (config.mode == DISPLAY_GRAYSCALE) {
            fast_display_set_gray_game_view(scaled, GAME_VIEW_FILL);
            return game_view_prepare_gray(scaled, out);
        }
        fast_display_set_gray_game(NULL);
        return game_view_convert_fast(scaled, out);
    }
    if (config.mode == DISPLAY_GRAYSCALE) {
        fast_display_set_gray_game(p);
        return gb_video_prepare_gray(v, p, out);
    }
    fast_display_set_gray_game(NULL);
    return gb_video_convert_fast(v, p, out);
}

/* Frame n may skip drawing only if frame n+1, paced like the loop below and costing as much as the
 * last rendered frame, completes before the first sample frame n itself could have served. */
static bool render_needed(int64_t epoch, uint32_t n, int64_t start, int64_t frame_us)
{
    int64_t deadline = atomic_load(&display_deadline);
    if (!deadline || !frame_us || start >= deadline) return true;
    if (start + frame_us > deadline) deadline += FAST_DISPLAY_IMAGE_PERIOD_US;
    int64_t next = epoch + (int64_t)gb_frame_time_us(n + 1);
    if (next < start + frame_us) next = start + frame_us;
    return next + frame_us + RENDER_MARGIN_US > deadline;
}

#include "session_emulator_impl.h"

static void snapshot(void)
{
    uint8_t *const packed = screen_packed_image();
    const bool rotated = orientation_rotated();
    if (atomic_load(&publish_completed) && !atomic_load(&paused)) {
        const uint8_t *frame = latest_frame_acquire(&completed_frame);
        if (rotated) orientation_rotate_packed(packed, frame);
        else memcpy(packed, frame, GB_PACKED_BYTES);
        return;
    }
    xSemaphoreTake(core_lock, portMAX_DELAY);
    if (rotated) orientation_rotate_packed(packed, gb_emulator_pixels());
    else memcpy(packed, gb_emulator_pixels(), GB_PACKED_BYTES);
    xSemaphoreGive(core_lock);
}

static void pause_core(void)
{
    atomic_store(&display_deadline, 0);
    set_paused(true);
    game_audio_set_playing(false);
    xSemaphoreTake(core_lock, portMAX_DELAY);
    atomic_store(&publish_completed, false);
    xSemaphoreGive(core_lock);
}

static void start_completed_frames(void)
{
    /* Seed even after a ROM change so no old cartridge image can leak into the first live snapshot. */
    xSemaphoreTake(core_lock, portMAX_DELAY);
    latest_frame_seed(&completed_frame, gb_emulator_pixels());
    atomic_store(&publish_completed, true);
    xSemaphoreGive(core_lock);
}

#include "session_saves_impl.h"
#include "session_display_impl.h"
#include "session_checkpoints_impl.h"
#include "session_selection_impl.h"
bool game_session_ready(void) { return game_ready; }
const char *game_session_name(void) { return current_game.name; }

esp_err_t game_session_set_video(const game_video_t *video)
{
    esp_err_t error = game_video_save(&current_game, video);
    if (!error) display_config_set_game_video(video);
    return error;
}

bool game_session_start(void)
{
    emulator_task_lock = xSemaphoreCreateMutex();
    core_lock = xSemaphoreCreateMutex();
    if (emulator_task_lock && core_lock && save_worker_start() &&
        xTaskCreatePinnedToCore(emulate, "gb_player", 8192, NULL, 4, &emulator_task, 1) == pdPASS) return true;
    ESP_LOGE(TAG, "PLAYER_START_FAILED,internal_free,%u,internal_largest,%u",
             (unsigned)heap_caps_get_free_size(MALLOC_CAP_INTERNAL),
             (unsigned)heap_caps_get_largest_free_block(MALLOC_CAP_INTERNAL));
    return false;
}
