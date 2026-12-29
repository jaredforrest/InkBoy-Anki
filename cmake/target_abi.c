/* Compiled only to extract SDK ABI values. This object is never linked. */
#include <errno.h>
#include <fcntl.h>
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <sys/types.h>
#include <unistd.h>

/* Symbol size preserves the value even for zero; no target execution needed. */
#define ABI(name, value) const unsigned char inkboy_abi_##name[(value) + 1] = {0}
#define CONSTANT(name) const unsigned char inkboy_abi_##name[(name) + 1] = {0}
#define TYPE(name, type) ABI(name##_SIZE, sizeof(type)); ABI(name##_ALIGN, _Alignof(type))
#define FIELD(name, type, field) ABI(name##_##field, offsetof(type, field))

CONSTANT(O_RDONLY);
CONSTANT(O_WRONLY);
CONSTANT(O_CREAT);
CONSTANT(O_EXCL);
CONSTANT(F_OK);
CONSTANT(ENOENT);
CONSTANT(EINTR);
CONSTANT(SEEK_SET);
CONSTANT(SEEK_CUR);
CONSTANT(SEEK_END);
TYPE(OFF_T, off_t);
TYPE(SSIZE_T, ssize_t);
TYPE(LONG, long);
TYPE(INT, int);
TYPE(SIZE_T, size_t);
TYPE(BOOL, bool);
TYPE(POINTER, void *);

/* Native and SDK structures that cross the Rust/C boundary. */
#include "driver/gpio.h"
#include "esp_pm.h"
#include "esp_heap_caps.h"
#include "esp_err.h"
#include "ws154_power.h"
#include "collection.h"
#include "deck_config.h"
#include "display_config.h"
#include "display_preset.h"
#include "epd_present.h"
#include "ssd1681_fast.h"
#include "font_atlas.h"
#include "latest_frame.h"
#include "fsrs.h"
#include "game_catalog.h"
#include "../components/esp32-ws154/components/epd_fast/gray_doses.h"
#include "gray_plan.h"
#include "gray_profile.h"
#include "anki_standalone_ui.h"
#include "preset_store.h"
#include "protobuf.h"
#include "anki_review_controls.h"
#include "scheduler.h"
#include "study_session.h"
#include "sync_client.h"
#include "sync_wire.h"
#include "esp_transport.h"
#include "game_view.h"
#include "drive_counters.h"
#include "zstd.h"

#include "abi/device_layouts.h"
#include "abi/application_layouts.h"
#include "abi/platform_types.h"
#include "abi/signatures.h"

/* Rust passes this shared lock only to the matching FreeRTOS entry points. */
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
_Static_assert(sizeof(portMUX_TYPE) == 8 && _Alignof(portMUX_TYPE) == 4, "lock layout");
_Static_assert(offsetof(portMUX_TYPE, owner) == 0 && offsetof(portMUX_TYPE, count) == 4, "lock fields");
_Static_assert(SPINLOCK_FREE == 0xb33fffff && portMUX_NO_TIMEOUT == -1, "lock constants");
_Static_assert(tskNO_AFFINITY == 0x7fffffff, "task affinity");
CONSTANT(CONFIG_FREERTOS_HZ);
#ifdef CONFIG_FREERTOS_CHECK_PORT_CRITICAL_COMPLIANCE
ABI(CHECK_CRITICAL, 1);
#else
ABI(CHECK_CRITICAL, 0);
#endif

#include "ws154_pins.h"
CONSTANT(WS154_BTN_PWR);

/* Only the SDK knows the enabled HTTP/TLS configuration fields. */
#include "esp_crt_bundle.h"
TYPE(HTTP_CONFIG, esp_http_client_config_t);
FIELD(HTTP_CONFIG, esp_http_client_config_t, url);
FIELD(HTTP_CONFIG, esp_http_client_config_t, method);
FIELD(HTTP_CONFIG, esp_http_client_config_t, timeout_ms);
FIELD(HTTP_CONFIG, esp_http_client_config_t, disable_auto_redirect);
FIELD(HTTP_CONFIG, esp_http_client_config_t, crt_bundle_attach);
FIELD(HTTP_CONFIG, esp_http_client_config_t, buffer_size);
FIELD(HTTP_CONFIG, esp_http_client_config_t, buffer_size_tx);
FIELD(HTTP_CONFIG, esp_http_client_config_t, event_handler);
FIELD(HTTP_CONFIG, esp_http_client_config_t, user_data);
FIELD(HTTP_EVENT, esp_http_client_event_t, event_id);
FIELD(HTTP_EVENT, esp_http_client_event_t, user_data);
FIELD(HTTP_EVENT, esp_http_client_event_t, header_key);
FIELD(HTTP_EVENT, esp_http_client_event_t, header_value);
CONSTANT(HTTP_EVENT_ON_HEADER);
CONSTANT(HTTP_METHOD_POST);
_Static_assert(sizeof(esp_http_client_method_t) == 4 && sizeof(esp_http_client_event_id_t) == 4, "HTTP enums");
SIGNATURE(esp_http_client_init, esp_http_client_handle_t (*)(const esp_http_client_config_t *));
SIGNATURE(esp_http_client_set_header, esp_err_t (*)(esp_http_client_handle_t, const char *, const char *));
SIGNATURE(esp_http_client_open, esp_err_t (*)(esp_http_client_handle_t, int));
SIGNATURE(esp_http_client_write, int (*)(esp_http_client_handle_t, const char *, int));
SIGNATURE(esp_http_client_fetch_headers, int64_t (*)(esp_http_client_handle_t));
SIGNATURE(esp_http_client_get_status_code, int (*)(esp_http_client_handle_t));
SIGNATURE(esp_http_client_read, int (*)(esp_http_client_handle_t, char *, int));
SIGNATURE(esp_http_client_is_complete_data_received, bool (*)(esp_http_client_handle_t));
SIGNATURE(esp_http_client_cleanup, esp_err_t (*)(esp_http_client_handle_t));
SIGNATURE(esp_crt_bundle_attach, esp_err_t (*)(void *));

#include "driver/i2c_master.h"
#include "wired_pad.h"
CONSTANT(WIRED_PAD_SDA);
CONSTANT(WIRED_PAD_SCL);
CONSTANT(WIRED_PAD_INT);
CONSTANT(I2C_NUM_1);
#include <sys/time.h>
CONSTANT(WS154_I2C_SDA);
CONSTANT(WS154_I2C_SCL);
CONSTANT(WS154_CODEC_RAIL);
CONSTANT(WS154_AMP_ENABLE);
CONSTANT(I2C_CLK_SRC_DEFAULT);
CONSTANT(I2C_ADDR_BIT_LEN_7);
_Static_assert(sizeof(time_t) == 8 && sizeof(struct timeval) == 16 &&
               offsetof(struct timeval, tv_usec) == 8, "RTC time");
_Static_assert(sizeof(i2c_master_bus_config_t) == 32 &&
    offsetof(i2c_master_bus_config_t, sda_io_num) == 4 &&
    offsetof(i2c_master_bus_config_t, scl_io_num) == 8 &&
    offsetof(i2c_master_bus_config_t, clk_source) == 12 &&
    offsetof(i2c_master_bus_config_t, glitch_ignore_cnt) == 16 &&
    offsetof(i2c_master_bus_config_t, flags) == 28, "RTC bus");
_Static_assert(sizeof(i2c_device_config_t) == 20 &&
    offsetof(i2c_device_config_t, device_address) == 4 &&
    offsetof(i2c_device_config_t, scl_speed_hz) == 8, "RTC device");

#include "esp_netif_sntp.h"
#include <time.h>
CONSTANT(CONFIG_LWIP_SNTP_MAX_SERVERS);
CONSTANT(IP_EVENT_STA_GOT_IP);
TYPE(SNTP_CONFIG, esp_sntp_config_t);
FIELD(SNTP_CONFIG, esp_sntp_config_t, servers);
FIELD(SNTP_CONFIG, esp_sntp_config_t, ip_event_to_renew);
TYPE(LOCAL_TM, struct tm);
FIELD(LOCAL_TM, struct tm, tm_year);
FIELD(LOCAL_TM, struct tm, tm_yday);
FIELD(LOCAL_TM, struct tm, tm_hour);
FIELD(LOCAL_TM, struct tm, tm_min);

#include "esp_system.h"
#include "gb_emulator.h"
CONSTANT(ESP_RST_PANIC);
CONSTANT(ESP_RST_INT_WDT);
CONSTANT(ESP_RST_TASK_WDT);
CONSTANT(ESP_RST_WDT);
CONSTANT(ESP_RST_BROWNOUT);
CONSTANT(GB_AUDIO_SAMPLE_RATE);
CONSTANT(WS154_BTN_BOOT);
CONSTANT(WS154_EPD_PWR);
CONSTANT(WS154_EPD_RST);
CONSTANT(WS154_EPD_DC);
CONSTANT(WS154_EPD_CS);
CONSTANT(WS154_EPD_CLK);
CONSTANT(WS154_EPD_MOSI);
CONSTANT(WS154_BATTERY_LATCH);
#ifdef CONFIG_PM_ENABLE
ABI(MENU_SLEEP_ENABLED, 1);
#else
ABI(MENU_SLEEP_ENABLED, 0);
#endif
CONSTANT(GPIO_MODE_INPUT);

/* Use the target SDK's exact Wi-Fi defaults. The two live SDK symbols are
 * bound in Rust at runtime and the build rejects any other relocations. */
TYPE(WIFI_INIT, wifi_init_config_t);
FIELD(WIFI_INIT, wifi_init_config_t, osi_funcs);
FIELD(WIFI_INIT, wifi_init_config_t, wpa_crypto_funcs);
TYPE(WIFI_HOOKS, wpa_crypto_funcs_t);
TYPE(WIFI_STATION, wifi_config_t);
FIELD(WIFI_STATION, wifi_config_t, sta);
ABI(WIFI_SSID, offsetof(wifi_config_t, sta.ssid));
ABI(WIFI_PASSWORD, offsetof(wifi_config_t, sta.password));
CONSTANT(WIFI_MODE_STA);
CONSTANT(WIFI_STORAGE_RAM);
CONSTANT(WIFI_IF_STA);
CONSTANT(WIFI_EVENT_STA_DISCONNECTED);
_Static_assert(sizeof(((wifi_config_t *)0)->sta.ssid) == 32 &&
               sizeof(((wifi_config_t *)0)->sta.password) == 64, "station bounds");
#define g_wifi_default_wpa_crypto_funcs {0}
const wifi_init_config_t wifi_defaults __attribute__((section(".inkboy_wifi"))) =
    WIFI_INIT_CONFIG_DEFAULT();
#undef g_wifi_default_wpa_crypto_funcs
