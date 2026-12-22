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

static bool copy_value(char *target, size_t capacity, const char *value)
{
    size_t count = strlen(value);
    if (count >= capacity) return false;
    memcpy(target, value, count + 1);
    return true;
}
static bool read_config(local_config_t *config)
{
    memset(config, 0, sizeof(*config));
    FILE *file = fopen(CONFIG, "r");
    if (!file) return false;
    char line[256];
    bool ok = true;
    while (fgets(line, sizeof(line), file)) {
        if (!strchr(line, '\n') && !feof(file)) { ok = false; break; }
        line[strcspn(line, "\r\n")] = 0;
        if (!line[0] || line[0] == '#') continue;
        char *value = strchr(line, '=');
        if (!value) { ok = false; break; }
        *value++ = 0;
        if (!strcmp(line, "ssid")) ok = copy_value(config->ssid, sizeof(config->ssid), value);
        else if (!strcmp(line, "password")) ok = copy_value(config->password, sizeof(config->password), value);
        else if (!strcmp(line, "key")) ok = copy_value(config->key, sizeof(config->key), value);
        else if (!strcmp(line, "timezone")) ok = copy_value(config->timezone, sizeof(config->timezone), value);
        else ok = false;
        if (!ok) break;
    }
    fclose(file);
    return ok && config->ssid[0] && config->key[0] && config->timezone[0];
}

static int minutes_west(int64_t seconds)
{
    time_t now = (time_t)seconds;
    struct tm local, utc;
    if (!localtime_r(&now, &local) || !gmtime_r(&now, &utc)) return 0;
    int day_delta = local.tm_yday - utc.tm_yday;
    if (local.tm_year > utc.tm_year) day_delta = 1;
    else if (local.tm_year < utc.tm_year) day_delta = -1;
    return -(day_delta * 1440 + (local.tm_hour - utc.tm_hour) * 60 + local.tm_min - utc.tm_min);
}
static bool sync_clock(void)
{
    esp_sntp_config_t config = ESP_NETIF_SNTP_DEFAULT_CONFIG("pool.ntp.org");
    if (esp_netif_sntp_init(&config) != ESP_OK) return false;
    bool ok = esp_netif_sntp_sync_wait(pdMS_TO_TICKS(12000)) == ESP_OK;
    esp_netif_sntp_deinit();
    if (ok) (void)clock_set_utc((int64_t)time(NULL));
    return ok;
}
static int64_t last_sync(void)
{
    FILE *file = fopen(LAST_SYNC, "r");
    if (!file) return 0;
    long long value = 0;
    if (fscanf(file, "%lld", &value) != 1) value = 0;
    fclose(file);
    return value;
}
static void mark_sync(void)
{
    FILE *file = fopen(LAST_SYNC, "w");
    if (!file) return;
    if (fprintf(file, "%lld\n", (long long)time(NULL)) > 0 && !fflush(file)) (void)fsync(fileno(file));
    fclose(file);
}
static bool sync_now(const local_config_t *config, bool manual)
{
    if (!screen_message("ANKI", "CONNECTING WIFI", "DIRECT ANKIWEB SYNC", "")) return false;
    if (!anki_wifi_start(config->ssid, config->password)) {
        if (manual) menu_notice("OFFLINE", "LOCAL REVIEWS SAFE", "SYNC LATER");
        return false;
    }
    if (!sync_clock()) {
        anki_wifi_stop();
        if (manual) menu_notice("TIME SYNC FAILED", "LOCAL REVIEWS SAFE", "TRY AGAIN LATER");
        return false;
    }
    if (!screen_message("ANKI", "SYNCING COLLECTION", "PLEASE WAIT", "")) { anki_wifi_stop(); return false; }
    char session[33];
    uint32_t random[4];
    esp_fill_random(random, sizeof(random));
    snprintf(session, sizeof(session), "%08lx%08lx%08lx%08lx", (unsigned long)random[0],
             (unsigned long)random[1], (unsigned long)random[2], (unsigned long)random[3]);
    anki_esp_context_t context = {.endpoint = "https://sync.ankiweb.net"};
    anki_sync_client_t client = {.transport = anki_esp_transport(&context), .key = config->key, .session = session};
    unsigned uploaded = 0;
    bool ok = anki_sync_refresh(&client, SNAPSHOT, JOURNAL, TEMPORARY, BACKUP, &uploaded);
    anki_wifi_stop();
    if (ok) mark_sync();
    ESP_LOGI(TAG, "Direct sync complete: %d, reviews: %u", ok, uploaded);
    if (manual) menu_notice(ok ? "SYNC COMPLETE" : "SYNC FAILED", ok ? "COLLECTION UPDATED" : "LOCAL REVIEWS SAFE", ok ? "READY TO REVIEW" : "TRY AGAIN LATER");
    return ok;
}

static bool draw_card(const anki_card_t *card, bool answer, unsigned rating, unsigned page,
                      unsigned *pages, unsigned *audio_field, unsigned *audio_source, bool *replay_audio)
{
    if (!inkboy_render_card_with_media(FONTS, card->deck_name, card->fields, card->layout, answer, page,
                                        pages, audio_field, audio_source, screen_panel())) return false;
    if (orientation_rotated()) {
        uint8_t *frame = screen_panel();
        for (unsigned i = 0; i < 2500; ++i) {
            uint8_t left = frame[i], right = frame[4999 - i];
            left = ((left & 0x55u) << 1) | ((left & 0xaau) >> 1);
            right = ((right & 0x55u) << 1) | ((right & 0xaau) >> 1);
            left = ((left & 0x33u) << 2) | ((left & 0xccu) >> 2);
            right = ((right & 0x33u) << 2) | ((right & 0xccu) >> 2);
            frame[i] = (right << 4) | (right >> 4);
            frame[4999 - i] = (left << 4) | (left >> 4);
        }
    }
    *replay_audio = (*audio_field != UINT_MAX || *audio_source != UINT_MAX) &&
        anki_audio_available(card->fields, *audio_field, *audio_source);
    screen_draw_anki_footer(screen_panel(), answer, rating, page, *pages, *replay_audio);
    return screen_present(true);
}
static int64_t current_millis(void)
{
    struct timeval now;
    gettimeofday(&now, NULL);
    return (int64_t)now.tv_sec * 1000 + now.tv_usec / 1000;
}

static void review_deck(const char *deck)
{
    int64_t now;
    if (!clock_now(&now)) { menu_notice("CLOCK REQUIRED", "SYNC ON WIFI FIRST", "THEN REVIEW OFFLINE"); return; }
    anki_study_session_t session;
    int status = anki_study_open(&session, SNAPSHOT, JOURNAL, now, minutes_west(now));
    if (status != SQLITE_OK) { menu_notice("COLLECTION ERROR", "SYNC ON WIFI FIRST", "CHECK SD CARD"); return; }
    anki_card_t card = {0};
    anki_deck_config_t config;
    uint8_t held = input_buttons();
    input_wait_release(); input_clear_events();
    bool stop = false;
    anki_audio_t audio = {0};
    while (!stop && !screen_failed()) {
        anki_card_clear(&card);
        status = anki_study_next(&session, deck, &card, &config);
        if (status != SQLITE_OK) {
            menu_notice(status == SQLITE_NOTFOUND ? "ALL DONE" : "REVIEW ERROR",
                        status == SQLITE_NOTFOUND ? "NO MORE DUE CARDS" : "CHECK COLLECTION", "BACK TO ANKI");
            break;
        }
        bool graded = false;
        anki_review_controls_t controls = ANKI_REVIEW_CONTROLS_DEFAULT;
        unsigned audio_field = UINT_MAX, audio_source = UINT_MAX;
        unsigned previous_audio = UINT_MAX, previous_source = UINT_MAX;
        bool replay_audio = false;
        int64_t shown = esp_timer_get_time();
        while (!graded && !stop && !screen_failed()) {
            if (!draw_card(&card, controls.answer, controls.rating, controls.page, &controls.pages, &audio_field, &audio_source, &replay_audio)) {
                menu_notice("CARD DISPLAY ERROR", "CHECK FONT FILES", "REVIEW NOT CHANGED"); stop = true; break;
            }
            if (audio_field != previous_audio || audio_source != previous_source) {
                anki_audio_stop(&audio);
                if (replay_audio) anki_audio_play(&audio, card.fields, audio_field, audio_source);
                previous_audio = audio_field; previous_source = audio_source;
            }
            bool changed = false, submit = false;
            while (!changed && !submit && !stop && !screen_failed()) {
                unsigned hardware = input_hardware_event();
                uint8_t raw = input_buttons(), pressed = raw & (uint8_t)~held;
                held = raw;
                unsigned action = anki_review_controls_step(&controls, hardware, pressed,
                                                               esp_timer_get_time(), input_board_idle());
                if (action & ANKI_ACTION_EXIT) { stop = true; break; }
                if (action & ANKI_ACTION_DRAW) {
                    anki_audio_stop(&audio);
                    changed = true;
                }
                if (action & ANKI_ACTION_FOOTER) {
                    anki_audio_stop(&audio);
                    screen_draw_anki_footer(screen_panel(), controls.answer, controls.rating,
                                            controls.page, controls.pages, replay_audio);
                    if (!screen_present(true)) { stop = true; break; }
                }
                if ((action & ANKI_ACTION_REPLAY) && replay_audio)
                    anki_audio_play(&audio, card.fields, audio_field, audio_source);
                submit = (action & ANKI_ACTION_SUBMIT) != 0;
                int busy = screen_service();
                if (busy < 0) { stop = true; break; }
                anki_audio_poll(&audio);
                if (!changed && !submit && !busy)
                    input_wait(anki_audio_deadline(&audio, esp_timer_get_time() + 30000));
            }
            if (submit) {
                anki_audio_stop(&audio);
                uint32_t duration = (uint32_t)((esp_timer_get_time() - shown) / 1000);
                if (!anki_study_grade(&session, JOURNAL, &card, &config, current_millis(), controls.rating + 1, duration)) {
                    menu_notice("REVIEW UNSAVED", "CHECK CARD OR SD", "TRY AGAIN"); stop = true;
                } else graded = true;
            }
        }
    }
    anki_audio_stop(&audio);
    anki_card_clear(&card);
    anki_study_close(&session);
    input_wait_release(); input_clear_events();
}

/* Keep the deck names for review filters and the display labels separately. */
enum { MAX_DECKS = 128 };
typedef struct {
    char *names[MAX_DECKS];
    const char *items[MAX_DECKS + 3];
    unsigned count;
} deck_menu_t;

static void clear_deck_menu(deck_menu_t *menu)
{
    for (unsigned i = 0; i < menu->count; i++) {
        free(menu->names[i]);
        free((void *)menu->items[i + 1]);
    }
    memset(menu, 0, sizeof(*menu));
}

static void load_deck_menu(deck_menu_t *menu)
{
    sqlite3 *db = NULL;
    if (anki_collection_open(SNAPSHOT, &db) != SQLITE_OK) return;
    sqlite3_stmt *statement = NULL;
    const char *sql = "select d.name COLLATE BINARY,n.mid,c.ord,max(instr(n.flds,'inkboy:v1:')>0 or instr(n.flds,'inkboy:v2:')>0) "
        "from decks d join cards c on c.did=d.id join notes n on n.id=c.nid where c.odid=0 "
        "group by d.name COLLATE BINARY,n.mid,c.ord order by d.name COLLATE BINARY";
    if (sqlite3_prepare_v2(db, sql, -1, &statement, NULL) == SQLITE_OK) {
        while (menu->count < MAX_DECKS && sqlite3_step(statement) == SQLITE_ROW) {
            unsigned i = menu->count;
            const char *name = (const char *)sqlite3_column_text(statement, 0);
            if (!name || !*name || (i && !strcmp(name, menu->names[i-1]))) continue;
            unsigned ordinal = (unsigned)sqlite3_column_int(statement, 2);
            bool legacy = ordinal == 0 && sqlite3_column_int(statement, 3);
            char metadata[ANKI_LAYOUT_CAPACITY];
            if (!legacy && !anki_template_layout(db, sqlite3_column_int64(statement, 1), ordinal, true, metadata)) continue;
            char *filter = strdup(name), *label = strdup(name);
            if (!filter || !label) { free(filter); free(label); break; }
            for (char *p = label; *p; p++) if (*p == 31) *p = '/';
            if (label[0] == 27) label[0] = '?';
            menu->names[i] = filter;
            menu->items[i + 1] = label;
            menu->count++;
        }
    }
    sqlite3_finalize(statement);
    sqlite3_close(db);
}

static void *json_allocate(size_t size)
{
    void *memory = heap_caps_malloc(size, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    return memory ? memory : malloc(size);
}

void anki_standalone_open(void)
{
    if (game_storage_mount() != ESP_OK) { menu_notice("ANKI SD ERROR", "CHECK SD CARD", "THEN TRY AGAIN"); return; }
    if (access(CONFIG, F_OK) != 0) { menu_notice("ANKI SETUP REQUIRED", "PREPARE STANDALONE.CFG", "ON THE SD CARD"); return; }
    local_config_t config;
    if (!read_config(&config)) { menu_notice("ANKI CONFIG ERROR", "CHECK STANDALONE.CFG", "ON THE SD CARD"); return; }
    setenv("TZ", config.timezone, 1); tzset();
    cJSON_Hooks hooks = {.malloc_fn = json_allocate, .free_fn = free};
    cJSON_InitHooks(&hooks);
    display_config_t prior = display_config_get(), mono = prior;
    mono.mode = DISPLAY_DITHERED;
    display_config_set(&mono);
    (void)anki_sync_recover_snapshot(SNAPSHOT, BACKUP);
    int64_t now = time(NULL), last = last_sync();
    if (access(SNAPSHOT, F_OK) != 0 || last <= 0 || now < last || now - last >= 86400) (void)sync_now(&config, false);
    deck_menu_t *menu = calloc(1, sizeof(*menu));
    if (!menu) {
        menu_notice("ANKI MEMORY ERROR", "TRY AGAIN", "");
    } else {
        unsigned selected = 0;
        load_deck_menu(menu);
        while (!screen_failed()) {
            unsigned sync_index = menu->count + 1;
            menu->items[0] = "REVIEW ALL";
            menu->items[sync_index] = "SYNC NOW";
            menu->items[sync_index + 1] = MENU_BACK;
            int choice = menu_choose("ANKI", "OFFLINE REVIEW", menu->items, sync_index + 2, &selected, NULL);
            if (choice < 0 || (unsigned)choice > sync_index) break;
            if ((unsigned)choice == sync_index) {
                clear_deck_menu(menu);
                (void)sync_now(&config, true);
                load_deck_menu(menu);
                selected = menu->count + 1;
                continue;
            }
            if (access(SNAPSHOT, F_OK) != 0)
                menu_notice("NO COLLECTION", "SYNC ON WIFI FIRST", "THEN REVIEW OFFLINE");
            else
                review_deck(choice == 0 ? "" : menu->names[choice - 1]);
        }
        clear_deck_menu(menu);
        free(menu);
    }
    if (!screen_failed() && access(JOURNAL, F_OK) == 0) (void)sync_now(&config, false);
    memset(&config, 0, sizeof(config));
    display_config_set(&prior);
}
