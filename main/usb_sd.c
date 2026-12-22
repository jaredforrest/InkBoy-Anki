#include "usb_sd.h"
#include "game_audio.h"
#include "game_session.h"
#include "game_storage.h"
#include "menu.h"
#include "power.h"
#include "screen.h"
#include "ws154_pins.h"
#include "driver/gpio.h"
#include "driver/rtc_io.h"
#include "driver/sdmmc_host.h"
#include "esp_attr.h"
#include "esp_log.h"
#include "esp_pm.h"
#include "esp_system.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "sdmmc_cmd.h"
#include "tinyusb.h"
#include "tinyusb_default_config.h"
#include "tinyusb_msc.h"
#include <stdatomic.h>
#include <stdint.h>

static const char *TAG = "usb_sd";
#define USB_SD_BOOT_MAGIC 0x53445553u
/* Retained across esp_restart only. Consume immediately on the next boot. */
static RTC_NOINIT_ATTR uint32_t boot_request;

bool usb_sd_take_boot_request(void)
{
    bool requested = esp_reset_reason() == ESP_RST_SW && boot_request == USB_SD_BOOT_MAGIC;
    boot_request = 0;
    return requested;
}

void usb_sd_request(void)
{
    if (!menu_confirm("USB SD CARD", "SAVE AND RESTART?", "ENTER USB MODE")) return;
    if (!game_session_ensure_saved()) return;
    if (game_storage_close() != ESP_OK) {
        menu_notice("SD CARD ERROR", "COULD NOT CLOSE CARD", "TRY AGAIN");
        return;
    }
    if (!screen_message("USB SD CARD", "CONNECT TO COMPUTER", "EJECT BEFORE EXIT", "HOLD BOOT TO EXIT")) return;
    game_audio_shutdown();
    (void)gpio_hold_en(WS154_BATTERY_LATCH);
    boot_request = USB_SD_BOOT_MAGIC;
    esp_restart();
}

/* Only the USB storage task uses the card in this boot. No player services run. */
static _Atomic bool host_active;
static esp_pm_lock_handle_t usb_power_lock;
static void usb_event(tinyusb_event_t *event, void *arg)
{
    (void)arg;
    if (event->id == TINYUSB_EVENT_ATTACHED) atomic_store(&host_active, true);
    if (event->id == TINYUSB_EVENT_DETACHED) atomic_store(&host_active, false);
}

static void storage_event(tinyusb_msc_storage_handle_t handle, tinyusb_msc_event_t *event, void *arg)
{
    (void)handle;
    (void)arg;
    /* TinyUSB transfers ownership back on a host eject. Never use the local
     * filesystem in this boot, even if TinyUSB mounts it after an eject. */
    if (event->id == TINYUSB_MSC_EVENT_FORMAT_REQUIRED) atomic_store(&host_active, false);
    if (event->id == TINYUSB_MSC_EVENT_MOUNT_COMPLETE) {
        atomic_store(&host_active, event->mount_point == TINYUSB_MSC_STORAGE_MOUNT_USB);
    }
}

static esp_err_t init_card(sdmmc_card_t *card)
{
    sdmmc_host_t host = SDMMC_HOST_DEFAULT();
    host.max_freq_khz = SDMMC_FREQ_DEFAULT;
    sdmmc_slot_config_t slot = SDMMC_SLOT_CONFIG_DEFAULT();
    slot.width = 1;
    slot.clk = WS154_SD_CLK;
    slot.cmd = WS154_SD_CMD;
    slot.d0 = WS154_SD_D0;
    esp_err_t err = host.init();
    if (err != ESP_OK) return err;
    err = sdmmc_host_init_slot(host.slot, &slot);
    if (err == ESP_OK) err = sdmmc_card_init(&host, card);
    if (err != ESP_OK) host.deinit();
    return err;
}

static void restart_normal(void)
{
    (void)gpio_hold_en(WS154_BATTERY_LATCH);
    esp_restart();
}

void usb_sd_run(void)
{
    esp_err_t err = power_enable_battery();
    gpio_deep_sleep_hold_dis();
    gpio_hold_dis(WS154_EPD_PWR);
    rtc_gpio_deinit(WS154_BTN_BOOT);
    const gpio_config_t boot = {.pin_bit_mask = 1ULL << WS154_BTN_BOOT,
        .mode = GPIO_MODE_INPUT, .pull_up_en = GPIO_PULLUP_ENABLE};
    if (err == ESP_OK) err = gpio_config(&boot);
    if (err == ESP_OK) {
        while (gpio_get_level(WS154_BTN_BOOT) == 0) vTaskDelay(pdMS_TO_TICKS(20));
    }
    static sdmmc_card_t card;
    tinyusb_msc_storage_handle_t storage = NULL;
    /* Keep CPU frequency stable while the USB device is active. */
    if (err == ESP_OK) err = esp_pm_lock_create(ESP_PM_CPU_FREQ_MAX, 0, "usb_sd", &usb_power_lock);
    if (err == ESP_OK) err = esp_pm_lock_acquire(usb_power_lock);
    if (err == ESP_OK) err = init_card(&card);
    if (err == ESP_OK) {
        const tinyusb_msc_storage_config_t config = {
            .medium.card = &card,
            .mount_point = TINYUSB_MSC_STORAGE_MOUNT_USB,
            .fat_fs = {.base_path = "/usb_sd", .do_not_format = true},
        };
        err = tinyusb_msc_new_storage_sdmmc(&config, &storage);
    }
    if (err == ESP_OK) err = tinyusb_msc_set_storage_callback(storage_event, NULL);
    if (err == ESP_OK) {
        tinyusb_config_t config = TINYUSB_DEFAULT_CONFIG(usb_event);
        config.task.size = 8192;
        err = tinyusb_driver_install(&config);
    }
    if (err != ESP_OK) {
        ESP_LOGE(TAG, "USB SD startup failed: %s", esp_err_to_name(err));
        (void)screen_message("USB SD ERROR", "CHECK SD CARD", "HOLD BOOT TO RESTART", "");
    }
    /* A long press exits after the host has ejected or disconnected.
     * If the host never enumerated, exit is also available. */
    unsigned held = 0;
    for (;;) {
        if (gpio_get_level(WS154_BTN_BOOT) == 0) {
            if (held < 100) ++held;
            if (held >= 100 && (err != ESP_OK || !atomic_load(&host_active))) {
                while (gpio_get_level(WS154_BTN_BOOT) == 0) vTaskDelay(pdMS_TO_TICKS(20));
                if (err != ESP_OK || !atomic_load(&host_active)) restart_normal();
            }
        } else held = 0;
        vTaskDelay(pdMS_TO_TICKS(20));
    }
}
