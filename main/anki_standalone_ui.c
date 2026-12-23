#include "anki_standalone_ui.h"
#include "anki_wifi.h"
#include "orientation.h"
#include "anki_audio.h"
#include "anki_review_controls.h"
#include <limits.h>
#include "clock.h"
#include "display_config.h"
#include "game_storage.h"
#include "gb_emulator.h"
#include "input.h"
#include "menu.h"
#include "screen.h"
#include "screen_draw.h"
#include "card_layout.h"
#include "esp_transport.h"
#include "study_session.h"
#include "sync_client.h"
#include "esp_random.h"
#include "esp_netif_sntp.h"
#include "esp_heap_caps.h"
#include "esp_timer.h"
#include "esp_log.h"
#include <sys/time.h>
#include <sys/stat.h>
#include <time.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>

#define ROOT "/sdcard/inkboy"
#define CONFIG ROOT "/standalone.cfg"
#define SNAPSHOT ROOT "/collection.anki2"
#define JOURNAL ROOT "/reviews.log"
#define TEMPORARY ROOT "/collection.new"
#define BACKUP ROOT "/collection.previous"
#define FONTS ROOT "/fonts"
#define LAST_SYNC ROOT "/last-sync"

static const char *TAG = "anki-local";
typedef struct {
    char ssid[33], password[65], key[129], timezone[96];
} local_config_t;

int inkboy_anki_minutes_west(int64_t seconds)
{
    time_t now = (time_t)seconds;
    struct tm local, utc;
    if (!localtime_r(&now, &local) || !gmtime_r(&now, &utc)) return 0;
    int day_delta = local.tm_yday - utc.tm_yday;
    if (local.tm_year > utc.tm_year) day_delta = 1;
    else if (local.tm_year < utc.tm_year) day_delta = -1;
    return -(day_delta * 1440 + (local.tm_hour - utc.tm_hour) * 60 + local.tm_min - utc.tm_min);
}
bool inkboy_anki_sync_clock(void)
{
    esp_sntp_config_t config = ESP_NETIF_SNTP_DEFAULT_CONFIG("pool.ntp.org");
    if (esp_netif_sntp_init(&config) != ESP_OK) return false;
    bool ok = esp_netif_sntp_sync_wait(pdMS_TO_TICKS(12000)) == ESP_OK;
    esp_netif_sntp_deinit();
    if (ok) (void)clock_set_utc((int64_t)time(NULL));
    return ok;
}
bool inkboy_anki_refresh(const char *key, unsigned *uploaded)
{
    char session[33];
    uint32_t random[4];
    esp_fill_random(random, sizeof(random));
    snprintf(session, sizeof(session), "%08lx%08lx%08lx%08lx", (unsigned long)random[0],
             (unsigned long)random[1], (unsigned long)random[2], (unsigned long)random[3]);
    anki_esp_context_t context = {.endpoint = "https://sync.ankiweb.net"};
    anki_sync_client_t client = {.transport = anki_esp_transport(&context), .key = key, .session = session};
    bool ok = anki_sync_refresh(&client, SNAPSHOT, JOURNAL, TEMPORARY, BACKUP, uploaded);
    ESP_LOGI(TAG, "Direct sync complete: %d, reviews: %u", ok, *uploaded);
    return ok;
}

int64_t inkboy_anki_current_millis(void)
{
    struct timeval now;
    gettimeofday(&now, NULL);
    return (int64_t)now.tv_sec * 1000 + now.tv_usec / 1000;
}

static void *json_allocate(size_t size)
{
    void *memory = heap_caps_malloc(size, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    return memory ? memory : malloc(size);
}

/* ESP-IDF setup and hardware integration. The Rust UI owns the menu and review loop. */
static display_config_t prior;

void inkboy_anki_prepare_hardware(const local_config_t *config)
{
    setenv("TZ", config->timezone, 1); tzset();
    cJSON_Hooks hooks = {.malloc_fn = json_allocate, .free_fn = free};
    cJSON_InitHooks(&hooks);
    prior = display_config_get();
    display_config_t mono = prior;
    mono.mode = DISPLAY_DITHERED;
    display_config_set(&mono);
}

void inkboy_anki_restore_hardware(void)
{
    display_config_set(&prior);
}
