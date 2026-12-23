#include "anki_wifi.h"
#include "esp_event.h"
#include "esp_log.h"
#include "esp_netif.h"
#include "esp_wifi.h"
#include "freertos/FreeRTOS.h"
#include "freertos/event_groups.h"
#include <string.h>

#define CONNECTED_BIT BIT0
static const char *TAG = "anki-wifi";
static EventGroupHandle_t wifi_events;
extern void inkboy_wifi_disconnected(void);
extern void inkboy_wifi_connected(void);
static esp_netif_t *wifi_netif;

static void wifi_event(void *arg, esp_event_base_t base, int32_t id, void *data)
{
    (void)arg; (void)data;
    if (base == WIFI_EVENT && id == WIFI_EVENT_STA_DISCONNECTED ) {
        inkboy_wifi_disconnected();
    } else if (base == IP_EVENT && id == IP_EVENT_STA_GOT_IP) {
        inkboy_wifi_connected();
    }
}

void inkboy_wifi_cleanup(void)
{
    (void)esp_wifi_disconnect();
    (void)esp_wifi_stop();
    (void)esp_event_handler_unregister(WIFI_EVENT, ESP_EVENT_ANY_ID, wifi_event);
    (void)esp_event_handler_unregister(IP_EVENT, IP_EVENT_STA_GOT_IP, wifi_event);
    if (wifi_netif) { esp_netif_destroy_default_wifi(wifi_netif); wifi_netif = NULL; }
    (void)esp_wifi_deinit();
    if (wifi_events) { vEventGroupDelete(wifi_events); wifi_events = NULL; }
}

esp_err_t inkboy_wifi_prepare(const char *ssid, const char *password)
{
    static bool netif_ready, event_loop_ready;
    if (!netif_ready) {
        esp_err_t error = esp_netif_init();
        if (error != ESP_OK) return error;
        netif_ready = true;
    }
    if (!event_loop_ready) {
        esp_err_t error = esp_event_loop_create_default();
        if (error != ESP_OK && error != ESP_ERR_INVALID_STATE) return error;
        event_loop_ready = true;
    }
    wifi_events = xEventGroupCreate();
    if (!wifi_events) return ESP_ERR_NO_MEM;
    wifi_netif = esp_netif_create_default_wifi_sta();
    if (!wifi_netif) return ESP_ERR_NO_MEM;
    wifi_init_config_t init = WIFI_INIT_CONFIG_DEFAULT();
    esp_err_t error = esp_wifi_init(&init);
    if (!error) error = esp_event_handler_register(WIFI_EVENT, ESP_EVENT_ANY_ID, wifi_event, NULL);
    if (!error) error = esp_event_handler_register(IP_EVENT, IP_EVENT_STA_GOT_IP, wifi_event, NULL);
    if (!error) error = esp_wifi_set_mode(WIFI_MODE_STA);
    if (!error) error = esp_wifi_set_storage(WIFI_STORAGE_RAM);
    wifi_config_t station = {0};
    memcpy(station.sta.ssid, ssid, strlen(ssid));
    memcpy(station.sta.password, password, strlen(password));
    if (!error) error = esp_wifi_set_config(WIFI_IF_STA, &station);
    if (!error) error = esp_wifi_start();
    return error;
}
void inkboy_wifi_set_connected(bool value)
{
    if (!wifi_events) return;
    if (value) xEventGroupSetBits(wifi_events, CONNECTED_BIT);
    else xEventGroupClearBits(wifi_events, CONNECTED_BIT);
}
bool inkboy_wifi_wait(void)
{
    return (xEventGroupWaitBits(wifi_events, CONNECTED_BIT, pdFALSE, pdTRUE,
                               pdMS_TO_TICKS(15000)) & CONNECTED_BIT) != 0;
}
void inkboy_wifi_log_start(esp_err_t error) { ESP_LOGE(TAG, "Wi-Fi start: %s", esp_err_to_name(error)); }
void inkboy_wifi_log_timeout(void) { ESP_LOGW(TAG, "Wi-Fi connection timed out"); }
