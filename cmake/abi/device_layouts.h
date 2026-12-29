#pragma once
TYPE(GPIO_CONFIG_T, gpio_config_t);
FIELD(GPIO_CONFIG_T, gpio_config_t, pin_bit_mask);
FIELD(GPIO_CONFIG_T, gpio_config_t, mode);
FIELD(GPIO_CONFIG_T, gpio_config_t, pull_up_en);
FIELD(GPIO_CONFIG_T, gpio_config_t, pull_down_en);
FIELD(GPIO_CONFIG_T, gpio_config_t, intr_type);
TYPE(ESP_PM_CONFIG_T, esp_pm_config_t);
FIELD(ESP_PM_CONFIG_T, esp_pm_config_t, max_freq_mhz);
FIELD(ESP_PM_CONFIG_T, esp_pm_config_t, min_freq_mhz);
FIELD(ESP_PM_CONFIG_T, esp_pm_config_t, light_sleep_enable);
TYPE(WS154_IDLE_CONFIG_T, ws154_idle_config_t);
FIELD(WS154_IDLE_CONFIG_T, ws154_idle_config_t, held);
FIELD(WS154_IDLE_CONFIG_T, ws154_idle_config_t, held_count);
FIELD(WS154_IDLE_CONFIG_T, ws154_idle_config_t, latch);
FIELD(WS154_IDLE_CONFIG_T, ws154_idle_config_t, backstop_us);
FIELD(WS154_IDLE_CONFIG_T, ws154_idle_config_t, user);
FIELD(WS154_IDLE_CONFIG_T, ws154_idle_config_t, can_sleep);
FIELD(WS154_IDLE_CONFIG_T, ws154_idle_config_t, arm);
FIELD(WS154_IDLE_CONFIG_T, ws154_idle_config_t, idle);
FIELD(WS154_IDLE_CONFIG_T, ws154_idle_config_t, woken);
FIELD(WS154_IDLE_CONFIG_T, ws154_idle_config_t, wait);
FIELD(WS154_IDLE_CONFIG_T, ws154_idle_config_t, poll);
FIELD(WS154_IDLE_CONFIG_T, ws154_idle_config_t, asleep);
FIELD(WS154_IDLE_CONFIG_T, ws154_idle_config_t, waking);
TYPE(WS154_IDLE_RESULT_T, ws154_idle_result_t);
FIELD(WS154_IDLE_RESULT_T, ws154_idle_result_t, tried);
FIELD(WS154_IDLE_RESULT_T, ws154_idle_result_t, slept);
FIELD(WS154_IDLE_RESULT_T, ws154_idle_result_t, polled);
FIELD(WS154_IDLE_RESULT_T, ws154_idle_result_t, error);
FIELD(WS154_IDLE_RESULT_T, ws154_idle_result_t, restored);
FIELD(WS154_IDLE_RESULT_T, ws154_idle_result_t, began_us);
TYPE(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t);
FIELD(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t, black_pulses);
FIELD(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t, light_halves);
FIELD(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t, dark_halves);
FIELD(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t, groups);
FIELD(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t, tile_edge);
FIELD(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t, keep_paths);
TYPE(EPD_PRESENT_MODE_T, epd_present_mode_t);
FIELD(EPD_PRESENT_MODE_T, epd_present_mode_t, mode);
FIELD(EPD_PRESENT_MODE_T, epd_present_mode_t, dither_black);
FIELD(EPD_PRESENT_MODE_T, epd_present_mode_t, dither_white);
TYPE(EPD_PRESENT_CONFIG_T, epd_present_config_t);
FIELD(EPD_PRESENT_CONFIG_T, epd_present_config_t, frame);
FIELD(EPD_PRESENT_CONFIG_T, epd_present_config_t, mode);
FIELD(EPD_PRESENT_CONFIG_T, epd_present_config_t, on_fail);
FIELD(EPD_PRESENT_CONFIG_T, epd_present_config_t, log_tag);
TYPE(EPD_PRESENT_T, epd_present_t);
FIELD(EPD_PRESENT_T, epd_present_t, config);
FIELD(EPD_PRESENT_T, epd_present_t, display);
FIELD(EPD_PRESENT_T, epd_present_t, analog);
FIELD(EPD_PRESENT_T, epd_present_t, mode);
FIELD(EPD_PRESENT_T, epd_present_t, dither_black);
FIELD(EPD_PRESENT_T, epd_present_t, dither_white);
FIELD(EPD_PRESENT_T, epd_present_t, updates);
FIELD(EPD_PRESENT_T, epd_present_t, settling);
FIELD(EPD_PRESENT_T, epd_present_t, last_drive);
FIELD(EPD_PRESENT_T, epd_present_t, gray_source);
FIELD(EPD_PRESENT_T, epd_present_t, gray_view);
TYPE(SSD1681_TIMING_T, ssd1681_timing_t);
FIELD(SSD1681_TIMING_T, ssd1681_timing_t, busy_us);
FIELD(SSD1681_TIMING_T, ssd1681_timing_t, activation_us);
FIELD(SSD1681_TIMING_T, ssd1681_timing_t, upload_us);
FIELD(SSD1681_TIMING_T, ssd1681_timing_t, upload_bytes);
#include "gb_video.h"
TYPE(GB_VIDEO, gb_video_t);
FIELD(GB_VIDEO, gb_video_t, previous);
FIELD(GB_VIDEO, gb_video_t, valid);
#include "fast_display.h"
_Static_assert(FAST_DISPLAY_IMAGE_PERIOD_US == 33334, "grayscale cadence");
#ifdef CONFIG_TINYUSB_MSC_ENABLED
#include "ws154_pins.h"
#include "esp_system.h"
#include "sdmmc_cmd.h"
#include "tinyusb.h"
#include "tinyusb_default_config.h"
#include "tinyusb_msc.h"
TYPE(USB, tinyusb_config_t);
TYPE(MSC, tinyusb_msc_storage_config_t);
TYPE(SD_CARD, sdmmc_card_t);
FIELD(USB, tinyusb_config_t, port);
FIELD(USB, tinyusb_config_t, event_cb);
ABI(USB_VBUS, offsetof(tinyusb_config_t, phy.vbus_monitor_io));
ABI(USB_STACK, offsetof(tinyusb_config_t, task.size));
ABI(USB_PRIO, offsetof(tinyusb_config_t, task.priority));
ABI(USB_CORE, offsetof(tinyusb_config_t, task.xCoreID));
FIELD(MSC, tinyusb_msc_storage_config_t, mount_point);
ABI(MSC_CARD, offsetof(tinyusb_msc_storage_config_t, medium.card));
ABI(MSC_BASE, offsetof(tinyusb_msc_storage_config_t, fat_fs.base_path));
ABI(MSC_PRESERVE, offsetof(tinyusb_msc_storage_config_t, fat_fs.do_not_format));
FIELD(USB_EVENT, tinyusb_event_t, id);
FIELD(MSC_EVENT, tinyusb_msc_event_t, id);
FIELD(MSC_EVENT, tinyusb_msc_event_t, mount_point);
CONSTANT(TINYUSB_PORT_FULL_SPEED_0);
CONSTANT(TINYUSB_DEFAULT_TASK_PRIO);
CONSTANT(TINYUSB_DEFAULT_TASK_AFFINITY);
CONSTANT(TINYUSB_EVENT_ATTACHED);
CONSTANT(TINYUSB_EVENT_DETACHED);
CONSTANT(TINYUSB_MSC_STORAGE_MOUNT_USB);
CONSTANT(TINYUSB_MSC_EVENT_MOUNT_COMPLETE);
CONSTANT(TINYUSB_MSC_EVENT_FORMAT_REQUIRED);
CONSTANT(ESP_PM_CPU_FREQ_MAX);
CONSTANT(ESP_RST_SW);
#endif
#if CONFIG_BT_BLE_ENABLED
#include "esp_bt.h"
#include "esp_bt_main.h"
#include "esp_gap_ble_api.h"
TYPE(BT, esp_bt_controller_config_t);
const esp_bt_controller_config_t bt_init __attribute__((section(".inkboy_bt"))) = BT_CONTROLLER_INIT_CONFIG_DEFAULT();
_Static_assert(sizeof(esp_bluedroid_config_t)==2 && ESP_BT_MODE_BLE==1 && ESP_BT_MODE_CLASSIC_BT==2,"Bluedroid config");
#define SCAN_FIELD(member) ABI(BLE_##member, offsetof(esp_ble_gap_cb_param_t, scan_rst.member))
SCAN_FIELD(search_evt);
SCAN_FIELD(bda);
SCAN_FIELD(ble_addr_type);
SCAN_FIELD(rssi);
SCAN_FIELD(ble_adv);
SCAN_FIELD(adv_data_len);
SCAN_FIELD(scan_rsp_len);
ABI(BLE_REQ,offsetof(esp_ble_gap_cb_param_t,ble_security.ble_req.bd_addr));
ABI(BLE_CONFIRM,offsetof(esp_ble_gap_cb_param_t,ble_security.key_notif.bd_addr));
CONSTANT(ESP_GAP_BLE_SCAN_PARAM_SET_COMPLETE_EVT);
CONSTANT(ESP_GAP_BLE_SCAN_RESULT_EVT);
_Static_assert(ESP_GAP_SEARCH_INQ_RES_EVT==0 && ESP_GAP_SEARCH_INQ_CMPL_EVT==1, "BLE inquiry events");
_Static_assert(sizeof(esp_ble_scan_params_t)==20 && offsetof(esp_ble_scan_params_t,scan_interval)==12 &&
               offsetof(esp_ble_scan_params_t,scan_duplicate)==16, "scan config");
_Static_assert(BLE_SCAN_TYPE_ACTIVE==1 && BLE_ADDR_TYPE_PUBLIC==0 && BLE_SCAN_FILTER_ALLOW_ALL==0 &&
               BLE_SCAN_DUPLICATE_ENABLE==1, "scan settings");
#endif
