#pragma once

/* ABI signatures for native calls whose scalar widths or variadic arguments
 * are especially easy to get wrong across the host and target toolchains. */
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include "esp_sleep.h"
#include "esp_system.h"
#include "esp_timer.h"
#include "driver/rtc_io.h"
#include "esp_wifi.h"
#include "freertos/task.h"
#define SIGNATURE(function, type) _Static_assert(     __builtin_types_compatible_p(__typeof__(&(function)), type),     "Native signature changed: " #function)

SIGNATURE(open, int (*)(const char *, int, ...));
SIGNATURE(close, int (*)(int));
SIGNATURE(read, ssize_t (*)(int, void *, size_t));
SIGNATURE(lseek, off_t (*)(int, off_t, int));
SIGNATURE(ftruncate, int (*)(int, off_t));
SIGNATURE(fsync, int (*)(int));
SIGNATURE(access, int (*)(const char *, int));
SIGNATURE(mkdir, int (*)(const char *, mode_t));
SIGNATURE(unlink, int (*)(const char *));
SIGNATURE(rename, int (*)(const char *, const char *));
SIGNATURE(remove, int (*)(const char *));
SIGNATURE(fopen, FILE *(*)(const char *, const char *));
SIGNATURE(fdopen, FILE *(*)(int, const char *));
SIGNATURE(fclose, int (*)(FILE *));
SIGNATURE(fread, size_t (*)(void *, size_t, size_t, FILE *));
SIGNATURE(fwrite, size_t (*)(const void *, size_t, size_t, FILE *));
SIGNATURE(fseek, int (*)(FILE *, long, int));
SIGNATURE(ftell, long (*)(FILE *));
SIGNATURE(fflush, int (*)(FILE *));
SIGNATURE(ferror, int (*)(FILE *));
SIGNATURE(feof, int (*)(FILE *));
SIGNATURE(fileno, int (*)(FILE *));
SIGNATURE(fgets, char *(*)(char *, int, FILE *));
SIGNATURE(fprintf, int (*)(FILE *, const char *, ...));
SIGNATURE(fscanf, int (*)(FILE *, const char *, ...));
SIGNATURE(opendir, DIR *(*)(const char *));
SIGNATURE(readdir, struct dirent *(*)(DIR *));
SIGNATURE(closedir, int (*)(DIR *));
SIGNATURE(malloc, void *(*)(size_t));
SIGNATURE(calloc, void *(*)(size_t, size_t));
SIGNATURE(realloc, void *(*)(void *, size_t));
SIGNATURE(free, void (*)(void *));
SIGNATURE(strdup, char *(*)(const char *));
SIGNATURE(logf, float (*)(float));
SIGNATURE(expf, float (*)(float));
SIGNATURE(expm1f, float (*)(float));
SIGNATURE(powf, float (*)(float, float));
/* GCC gives the roundf builtin an additional type attribute. */
static float (*const check_roundf)(float) __attribute__((unused)) = roundf;
SIGNATURE(heap_caps_malloc, void *(*)(size_t, uint32_t));
SIGNATURE(heap_caps_calloc, void *(*)(size_t, size_t, uint32_t));
SIGNATURE(heap_caps_realloc, void *(*)(void *, size_t, uint32_t));
SIGNATURE(heap_caps_free, void (*)(void *));
SIGNATURE(heap_caps_get_free_size, size_t (*)(uint32_t));
SIGNATURE(heap_caps_get_largest_free_block, size_t (*)(uint32_t));
SIGNATURE(heap_caps_get_allocated_size, size_t (*)(void *));
SIGNATURE(esp_timer_get_time, int64_t (*)(void));
SIGNATURE(esp_pm_configure, esp_err_t (*)(const void *));
SIGNATURE(esp_pm_get_configuration, esp_err_t (*)(void *));
SIGNATURE(gpio_config, esp_err_t (*)(const gpio_config_t *));
SIGNATURE(gpio_set_level, esp_err_t (*)(gpio_num_t, uint32_t));
SIGNATURE(gpio_get_level, int (*)(gpio_num_t));
SIGNATURE(gpio_hold_en, esp_err_t (*)(gpio_num_t));
SIGNATURE(gpio_hold_dis, esp_err_t (*)(gpio_num_t));
SIGNATURE(gpio_deep_sleep_hold_en, void (*)(void));
SIGNATURE(rtc_gpio_pullup_en, esp_err_t (*)(gpio_num_t));
SIGNATURE(rtc_gpio_pulldown_dis, esp_err_t (*)(gpio_num_t));
SIGNATURE(esp_sleep_enable_ext0_wakeup, esp_err_t (*)(gpio_num_t, int));
SIGNATURE(esp_wifi_connect, esp_err_t (*)(void));
SIGNATURE(vTaskDelay, void (*)(TickType_t));
SIGNATURE(nvs_open, esp_err_t (*)(const char *, nvs_open_mode_t, nvs_handle_t *));
SIGNATURE(nvs_close, void (*)(nvs_handle_t));
SIGNATURE(nvs_commit, esp_err_t (*)(nvs_handle_t));
SIGNATURE(nvs_get_blob, esp_err_t (*)(nvs_handle_t, const char *, void *, size_t *));
SIGNATURE(nvs_get_str, esp_err_t (*)(nvs_handle_t, const char *, char *, size_t *));
SIGNATURE(nvs_get_u8, esp_err_t (*)(nvs_handle_t, const char *, uint8_t *));
SIGNATURE(nvs_set_blob, esp_err_t (*)(nvs_handle_t, const char *, const void *, size_t));
SIGNATURE(nvs_set_str, esp_err_t (*)(nvs_handle_t, const char *, const char *));
SIGNATURE(nvs_set_u8, esp_err_t (*)(nvs_handle_t, const char *, uint8_t));
TYPE(GPIO_NUM_T, gpio_num_t);
TYPE(TICK_TYPE_T, TickType_t);
TYPE(NVS_HANDLE_T, nvs_handle_t);
TYPE(NVS_OPEN_MODE_T, nvs_open_mode_t);
TYPE(ESP_ERR_T, esp_err_t);
TYPE(SQLITE_INT64, sqlite3_int64);
TYPE(CJSON_BOOL, cJSON_bool);

SIGNATURE(sqlite3_open_v2, int (*)(const char *, sqlite3 **, int, const char *));
SIGNATURE(sqlite3_close, int (*)(sqlite3 *));
SIGNATURE(sqlite3_prepare_v2, int (*)(sqlite3 *, const char *, int, sqlite3_stmt **, const char **));
SIGNATURE(sqlite3_bind_int, int (*)(sqlite3_stmt *, int, int));
SIGNATURE(sqlite3_bind_int64, int (*)(sqlite3_stmt *, int, sqlite3_int64));
SIGNATURE(sqlite3_bind_text, int (*)(sqlite3_stmt *, int, const char *, int, void (*)(void *)));
SIGNATURE(sqlite3_step, int (*)(sqlite3_stmt *));
SIGNATURE(sqlite3_finalize, int (*)(sqlite3_stmt *));
SIGNATURE(sqlite3_column_blob, const void *(*)(sqlite3_stmt *, int));
SIGNATURE(sqlite3_column_bytes, int (*)(sqlite3_stmt *, int));
SIGNATURE(sqlite3_column_int, int (*)(sqlite3_stmt *, int));
SIGNATURE(sqlite3_column_int64, sqlite3_int64 (*)(sqlite3_stmt *, int));
SIGNATURE(sqlite3_column_text, const unsigned char *(*)(sqlite3_stmt *, int));
SIGNATURE(sqlite3_exec, int (*)(sqlite3 *, const char *, int (*)(void *, int, char **, char **), void *, char **));
SIGNATURE(sqlite3_vfs_register, int (*)(sqlite3_vfs *, int));
SIGNATURE(sqlite3_config, int (*)(int, ...));
SIGNATURE(sqlite3_os_init, int (*)(void));
SIGNATURE(sqlite3_os_end, int (*)(void));

SIGNATURE(cJSON_CreateObject, cJSON *(*)(void));
SIGNATURE(cJSON_CreateArray, cJSON *(*)(void));
SIGNATURE(cJSON_CreateNumber, cJSON *(*)(double));
SIGNATURE(cJSON_CreateBool, cJSON *(*)(cJSON_bool));
SIGNATURE(cJSON_CreateString, cJSON *(*)(const char *));
SIGNATURE(cJSON_CreateNull, cJSON *(*)(void));
SIGNATURE(cJSON_Delete, void (*)(cJSON *));
SIGNATURE(cJSON_Parse, cJSON *(*)(const char *));
SIGNATURE(cJSON_ParseWithLength, cJSON *(*)(const char *, size_t));
SIGNATURE(cJSON_ParseWithLengthOpts, cJSON *(*)(const char *, size_t, const char **, cJSON_bool));
SIGNATURE(cJSON_PrintUnformatted, char *(*)(const cJSON *));
SIGNATURE(cJSON_GetArraySize, int (*)(const cJSON *));
SIGNATURE(cJSON_GetArrayItem, cJSON *(*)(const cJSON *, int));
SIGNATURE(cJSON_GetObjectItemCaseSensitive, cJSON *(*)(const cJSON *, const char *));
SIGNATURE(cJSON_GetStringValue, char *(*)(const cJSON *));
SIGNATURE(cJSON_GetNumberValue, double (*)(const cJSON *));
SIGNATURE(cJSON_IsArray, cJSON_bool (*)(const cJSON *));
SIGNATURE(cJSON_IsBool, cJSON_bool (*)(const cJSON *));
SIGNATURE(cJSON_IsNull, cJSON_bool (*)(const cJSON *));
SIGNATURE(cJSON_IsNumber, cJSON_bool (*)(const cJSON *));
SIGNATURE(cJSON_IsObject, cJSON_bool (*)(const cJSON *));
SIGNATURE(cJSON_IsString, cJSON_bool (*)(const cJSON *));
SIGNATURE(cJSON_IsTrue, cJSON_bool (*)(const cJSON *));
SIGNATURE(cJSON_Duplicate, cJSON *(*)(const cJSON *, cJSON_bool));
SIGNATURE(cJSON_AddItemToObject, cJSON_bool (*)(cJSON *, const char *, cJSON *));
SIGNATURE(cJSON_AddItemToArray, cJSON_bool (*)(cJSON *, cJSON *));
SIGNATURE(cJSON_AddBoolToObject, cJSON *(*)(cJSON *, const char *, cJSON_bool));
SIGNATURE(cJSON_ReplaceItemViaPointer, cJSON_bool (*)(cJSON *, cJSON *, cJSON *));
SIGNATURE(cJSON_ReplaceItemInArray, cJSON_bool (*)(cJSON *, int, cJSON *));
SIGNATURE(cJSON_ReplaceItemInObjectCaseSensitive, cJSON_bool (*)(cJSON *, const char *, cJSON *));
SIGNATURE(cJSON_DeleteItemFromObjectCaseSensitive, void (*)(cJSON *, const char *));
SIGNATURE(cJSON_free, void (*)(void *));

SIGNATURE(ZSTD_compressBound, size_t (*)(size_t));
SIGNATURE(ZSTD_compress, size_t (*)(void *, size_t, const void *, size_t, int));
SIGNATURE(ZSTD_isError, unsigned (*)(size_t));
SIGNATURE(ZSTD_createDCtx, ZSTD_DCtx *(*)(void));
SIGNATURE(ZSTD_freeDCtx, size_t (*)(ZSTD_DCtx *));
SIGNATURE(ZSTD_DCtx_setParameter, size_t (*)(ZSTD_DCtx *, ZSTD_dParameter, int));
SIGNATURE(ZSTD_decompressStream, size_t (*)(ZSTD_DStream *, ZSTD_outBuffer *, ZSTD_inBuffer *));
TYPE(ZSTD_DPARAMETER, ZSTD_dParameter);

_Static_assert((off_t)-1 < 0 && (ssize_t)-1 < 0, "File offsets and read results must be signed");
_Static_assert((mode_t)-1 > 0, "File modes must be unsigned");
_Static_assert((TickType_t)-1 > 0 && (nvs_handle_t)-1 > 0, "Handles and ticks must be unsigned");
_Static_assert(sizeof(float) == 4 && sizeof(double) == 8, "Unexpected floating-point ABI");

#include "gdem_darkness.h"
#include "snapshot_vfs.h"
SIGNATURE(gdem_darkness_load, void (*)(nvs_handle_t));
SIGNATURE(gdem_darkness, unsigned (*)(void));
SIGNATURE(gdem_darkness_name, const char *(*)(unsigned));
SIGNATURE(gdem_darkness_save, bool (*)(unsigned));
SIGNATURE(snapshot_vfs_register, int (*)(void));

#include "esp_sleep.h"
#include "freertos/queue.h"
CONSTANT(ESP_SLEEP_WAKEUP_GPIO);
CONSTANT(GPIO_INTR_LOW_LEVEL);
CONSTANT(GPIO_INTR_HIGH_LEVEL);
_Static_assert(tskNO_AFFINITY == 0x7fffffff && eIncrement == 2 &&
               queueQUEUE_TYPE_BINARY_SEMAPHORE == 3, "input watcher FreeRTOS ABI");

#if CONFIG_BT_BLE_ENABLED
#include "esp_hidh.h"
CONSTANT(ESP_HIDH_OPEN_EVENT);
CONSTANT(ESP_HIDH_INPUT_EVENT);
CONSTANT(ESP_HIDH_CLOSE_EVENT);
CONSTANT(ESP_BLE_SM_AUTHEN_REQ_MODE);
CONSTANT(ESP_BLE_SM_IOCAP_MODE);
CONSTANT(ESP_LE_AUTH_BOND);
CONSTANT(ESP_IO_CAP_NONE);
CONSTANT(ESP_HID_TRANSPORT_BLE);
CONSTANT(ESP_GAP_BLE_NC_REQ_EVT);
CONSTANT(ESP_GAP_BLE_SEC_REQ_EVT);
TYPE(HID_CONFIG, esp_hidh_config_t);
FIELD(HID_CONFIG, esp_hidh_config_t, callback);
FIELD(HID_CONFIG, esp_hidh_config_t, event_stack_size);
FIELD(HID_CONFIG, esp_hidh_config_t, callback_arg);
ABI(HID_DEVICE, offsetof(esp_hidh_event_data_t, open.dev));
ABI(HID_STATUS, offsetof(esp_hidh_event_data_t, open.status));
ABI(HID_REPORT, offsetof(esp_hidh_event_data_t, input.report_id));
ABI(HID_LENGTH, offsetof(esp_hidh_event_data_t, input.length));
ABI(HID_BYTES, offsetof(esp_hidh_event_data_t, input.data));
#endif
#include "driver/usb_serial_jtag.h"
TYPE(PROBE_JTAG, usb_serial_jtag_driver_config_t);
FIELD(PROBE_JTAG, usb_serial_jtag_driver_config_t, tx_buffer_size);
FIELD(PROBE_JTAG, usb_serial_jtag_driver_config_t, rx_buffer_size);
