#include "ble_gamepad.h"
#include "esp_hidh.h"
#include "esp_hid_gap.h"
#include "esp_log.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include <string.h>

static const char *TAG = "gamepad";
extern void inkboy_ble_open(int status);
extern void inkboy_ble_input(unsigned report, const uint8_t *data, size_t length);
extern void inkboy_ble_closed(void);
extern bool inkboy_ble_stopping(void);
extern void inkboy_ble_connect_task(void);

static void hid_event(void *arg, esp_event_base_t base, int32_t id, void *data)
{
    (void)arg; (void)base;
    esp_hidh_event_data_t *event = data;
    switch (id) {
    case ESP_HIDH_OPEN_EVENT:
        inkboy_ble_open(event->open.status);
        ESP_LOGI(TAG, "PAD_OPEN,status,%d,name,%s", event->open.status,
                 event->open.status == ESP_OK ? esp_hidh_dev_name_get(event->open.dev) : "failed");
        if (event->open.status == ESP_OK) esp_hidh_dev_dump(event->open.dev, stdout);
        break;
    case ESP_HIDH_INPUT_EVENT:
        inkboy_ble_input(event->input.report_id, event->input.data, event->input.length);
        break;
    case ESP_HIDH_CLOSE_EVENT:
        inkboy_ble_closed();
        ESP_LOGI(TAG, "PAD_DISCONNECTED: released all buttons; rescanning");
        break;
    default: break;
    }
}

esp_hidh_dev_t *inkboy_ble_scan_connect(void)
{
    size_t count = 0;
    esp_hid_scan_result_t *results = NULL;
    esp_hidh_dev_t *opened = NULL;
    ESP_LOGI(TAG, "PAD_SCAN: looking for ESP32 Gamepad");
    esp_err_t error = esp_hid_scan(3, &count, &results);
    if (error == ESP_OK) {
        for (esp_hid_scan_result_t *r = results; r && !inkboy_ble_stopping(); r = r->next) {
            if (r->transport == ESP_HID_TRANSPORT_BLE && r->name && !strcmp(r->name, "ESP32 Gamepad")) {
                ESP_LOGI(TAG, "PAD_CONNECT,rssi,%d", r->rssi);
                opened = esp_hidh_dev_open(r->bda, r->transport, r->ble.addr_type);
                if (!opened) ESP_LOGW(TAG, "PAD_CONNECT_FAILED; retrying");
                break;
            }
        }
    } else ESP_LOGW(TAG, "PAD_SCAN_FAILED,%s", esp_err_to_name(error));
    esp_hid_scan_results_free(results);
    return opened;
}

esp_err_t inkboy_ble_init_stack(void)
{
    esp_err_t error = esp_hid_gap_init(HIDH_BLE_MODE);
    if (error != ESP_OK) return error;
    error = esp_ble_gattc_register_callback(esp_hidh_gattc_event_handler);
    if (error != ESP_OK) return error;
    esp_ble_auth_req_t auth = ESP_LE_AUTH_BOND;
    esp_ble_io_cap_t io = ESP_IO_CAP_NONE;
    error = esp_ble_gap_set_security_param(ESP_BLE_SM_AUTHEN_REQ_MODE, &auth, sizeof(auth));
    if (error != ESP_OK) return error;
    error = esp_ble_gap_set_security_param(ESP_BLE_SM_IOCAP_MODE, &io, sizeof(io));
    if (error != ESP_OK) return error;
    const esp_hidh_config_t config = {
        .callback = hid_event, .event_stack_size = 4096, .callback_arg = NULL,
    };
    return esp_hidh_init(&config);
}


static void connect_task(void *unused) { (void)unused; inkboy_ble_connect_task(); vTaskDelete(NULL); }
bool inkboy_ble_spawn(void) { return xTaskCreatePinnedToCore(connect_task, "pad_connect", 6144, NULL, 2, NULL, 0) == pdPASS; }
void inkboy_ble_delay(unsigned ms) { vTaskDelay(pdMS_TO_TICKS(ms)); }
esp_err_t inkboy_ble_close(esp_hidh_dev_t *device) { return esp_hidh_dev_close(device); }
void inkboy_ble_log_buttons(uint8_t buttons) { ESP_LOGI(TAG, "PAD_BUTTONS,%02x", buttons); }
