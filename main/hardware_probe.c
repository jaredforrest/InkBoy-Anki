#include <errno.h>
#include "hardware_probe.h"
#include "game_session.h"
#include "game_storage.h"
#include "display_config.h"
#include "screen.h"
#include "screen_draw.h"
#include "anki_wifi.h"
#include "clock.h"
#include "driver/usb_serial_jtag.h"
#include "esp_heap_caps.h"
#include "esp_log.h"
#include "esp_timer.h"
#include "esp_netif_sntp.h"
#include "esp_random.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "card_layout.h"
#include "study_session.h"
#include "sync_client.h"
#include "esp_transport.h"
#include "esp_crt_bundle.h"
#include <sys/stat.h>
#include <sys/time.h>
#include <unistd.h>
#include <string.h>
#include <stdio.h>
#include <stdlib.h>

#define TEST_ROOT "/sdcard/inkboy-test"
#define PROD_ROOT "/sdcard/inkboy"
static const char *TAG = "physical-test";
extern const uint8_t rom_start[] asm("_binary_big2small_gb_start");
extern const uint8_t rom_end[] asm("_binary_big2small_gb_end");

static void memory(const char *phase) {
    ESP_LOGI(TAG,
             "MEM %s internal=%u largest=%u min=%u psram=%u largest_psram=%u min_psram=%u stack=%u",
             phase, (unsigned)heap_caps_get_free_size(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT),
             (unsigned)heap_caps_get_largest_free_block(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT),
             (unsigned)heap_caps_get_minimum_free_size(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT),
             (unsigned)heap_caps_get_free_size(MALLOC_CAP_SPIRAM),
             (unsigned)heap_caps_get_largest_free_block(MALLOC_CAP_SPIRAM),
             (unsigned)heap_caps_get_minimum_free_size(MALLOC_CAP_SPIRAM),
             (unsigned)uxTaskGetStackHighWaterMark(NULL));
}
static bool mount(void) {
    if (game_storage_mount() != ESP_OK) {
        ESP_LOGE(TAG, "SD_MOUNT_FAILED");
        return false;
    }
    mkdir(TEST_ROOT, 0700);
    mkdir(TEST_ROOT "/fonts", 0700);
    mkdir(PROD_ROOT "/fonts", 0700);
    return true;
}
static bool allowed_path(const char *name, char *path, size_t size) {
    if (!strcmp(name, "test.cfg"))
        snprintf(path, size, TEST_ROOT "/test.cfg");
    else if (!strcmp(name, "standalone.cfg"))
        snprintf(path, size, PROD_ROOT "/standalone.cfg");
    else {
        unsigned font;
        char tail;
        if (sscanf(name, "font-%u.ibf%c", &font, &tail) != 1)
            return false;
        const unsigned sizes[] = {10, 12, 14, 16, 18, 20, 24, 28, 32, 40, 48, 64};
        bool found = false;
        for (unsigned i = 0; i < sizeof(sizes) / sizeof(sizes[0]); i++)
            if (font == sizes[i])
                found = true;
        if (!found)
            return false;
        snprintf(path, size, PROD_ROOT "/fonts/%s", name);
    }
    return true;
}
static void receive_file(const char *name, unsigned length) {
    char path[128], temp[136];
    if (!length || length > 2000000 || !mount() || !allowed_path(name, path, sizeof(path))) {
        ESP_LOGE(TAG, "PUT_REJECTED");
        return;
    }
    snprintf(temp, sizeof(temp), "%s.tmp", path);
    FILE *file = fopen(temp, "wb");
    if (!file) {
        ESP_LOGE(TAG, "PUT_OPEN_FAILED");
        return;
    }
    ESP_LOGI(TAG, "PUT_READY %u", length);
    uint8_t buffer[512];
    unsigned received = 0;
    bool ok = true;
    while (received < length) {
        unsigned wanted = length - received;
        if (wanted > sizeof(buffer))
            wanted = sizeof(buffer);
        int n = usb_serial_jtag_read_bytes(buffer, wanted, pdMS_TO_TICKS(5000));
        if (n <= 0 || fwrite(buffer, 1, (size_t)n, file) != (size_t)n) {
            ok = false;
            break;
        }
        received += (unsigned)n;
    }
    ok = ok && !fflush(file) && !fsync(fileno(file));
    if (fclose(file))
        ok = false;
    if (ok) {
        unlink(path);
        ok = rename(temp, path) == 0;
    } else
        unlink(temp);
    ESP_LOGI(TAG, "PUT_DONE %s %u %d", name, received, ok);
}

#ifndef INKBOY_PHYSICAL_BASELINE
#include "probe_transport_impl.h"
#include "probe_review_impl.h"
#include "probe_live_impl.h"
static void cleanup(void) {
    const char *files[] = {TEST_ROOT "/test.cfg",
                           TEST_ROOT "/test.cfg.tmp",
                           TEST_ROOT "/collection.anki2",
                           TEST_ROOT "/collection.new",
                           TEST_ROOT "/collection.previous",
                           TEST_ROOT "/reviews.log",
                           TEST_ROOT "/live.anki2"};
    bool ok = true;
    for (unsigned i = 0; i < sizeof(files) / sizeof(files[0]); i++)
        if (unlink(files[i]) && errno != ENOENT)
            ok = false;
    rmdir(TEST_ROOT "/fonts");
    if (rmdir(TEST_ROOT) && errno != ENOENT)
        ok = false;
    ESP_LOGI(TAG, "CLEANUP %d", ok);
}
#endif
static void handle_command(char *line) {
    unsigned length;
    char name[64];
    if (sscanf(line, "put %63s %u", name, &length) == 2)
        receive_file(name, length);
    else if (!strcmp(line, "bench") || !strcmp(line, "bench-dither")) {
        display_config_t prior = display_config_get(), test = prior;
        if (!strcmp(line, "bench-dither")) {
            test.mode = DISPLAY_DITHERED;
            display_config_set(&test);
        }
        memory("before_game");
        bool ok = game_session_physical_benchmark(rom_start, (size_t)(rom_end - rom_start), 17);
        ESP_LOGI(TAG, "GAME_TEST_FINISHED %d", ok);
        memory("after_game");
        display_config_set(&prior);
    }
#ifndef INKBOY_PHYSICAL_BASELINE
    else if (!strcmp(line, "anki"))
        run_anki();
    else if (!strcmp(line, "live"))
        run_live();
    else if (!strcmp(line, "cleanup"))
        cleanup();
#endif
    else if (!strcmp(line, "mem"))
        memory("manual");
    else if (!strcmp(line, "mount"))
        ESP_LOGI(TAG, "MOUNT %d", mount());
}
void hardware_probe_run(void) {
    usb_serial_jtag_driver_config_t driver = {.tx_buffer_size = 1024, .rx_buffer_size = 2048};
    esp_err_t error = usb_serial_jtag_driver_install(&driver);
    ESP_LOGI(TAG, "PROBE_READY %d", error);
    memory("home");
    char line[128];
    unsigned n = 0;
    for (;;) {
        char b;
        if (usb_serial_jtag_read_bytes(&b, 1, pdMS_TO_TICKS(100)) <= 0)
            continue;
        if (b == '\n' || b == '\r') {
            line[n] = 0;
            if (n)
                handle_command(line);
            n = 0;
        } else if (n + 1 < sizeof(line))
            line[n++] = b;
        else
            n = 0;
    }
}
