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

TYPE(ANKI_CARD_T, anki_card_t);
FIELD(ANKI_CARD_T, anki_card_t, id);
FIELD(ANKI_CARD_T, anki_card_t, note_id);
FIELD(ANKI_CARD_T, anki_card_t, deck_id);
FIELD(ANKI_CARD_T, anki_card_t, ordinal);
FIELD(ANKI_CARD_T, anki_card_t, type);
FIELD(ANKI_CARD_T, anki_card_t, queue);
FIELD(ANKI_CARD_T, anki_card_t, due);
FIELD(ANKI_CARD_T, anki_card_t, interval);
FIELD(ANKI_CARD_T, anki_card_t, factor);
FIELD(ANKI_CARD_T, anki_card_t, reps);
FIELD(ANKI_CARD_T, anki_card_t, lapses);
FIELD(ANKI_CARD_T, anki_card_t, remaining);
FIELD(ANKI_CARD_T, anki_card_t, data);
FIELD(ANKI_CARD_T, anki_card_t, fields);
FIELD(ANKI_CARD_T, anki_card_t, deck_name);
FIELD(ANKI_CARD_T, anki_card_t, modified);
FIELD(ANKI_CARD_T, anki_card_t, original_deck_id);
FIELD(ANKI_CARD_T, anki_card_t, usn);
FIELD(ANKI_CARD_T, anki_card_t, original_due);
FIELD(ANKI_CARD_T, anki_card_t, flags);
FIELD(ANKI_CARD_T, anki_card_t, layout);

TYPE(ANKI_DECK_CONFIG_T, anki_deck_config_t);
FIELD(ANKI_DECK_CONFIG_T, anki_deck_config_t, scheduler);
FIELD(ANKI_DECK_CONFIG_T, anki_deck_config_t, new_per_day);
FIELD(ANKI_DECK_CONFIG_T, anki_deck_config_t, reviews_per_day);
FIELD(ANKI_DECK_CONFIG_T, anki_deck_config_t, bury_new);
FIELD(ANKI_DECK_CONFIG_T, anki_deck_config_t, bury_reviews);
FIELD(ANKI_DECK_CONFIG_T, anki_deck_config_t, bury_learning);
FIELD(ANKI_DECK_CONFIG_T, anki_deck_config_t, cap_answer_seconds);
FIELD(ANKI_DECK_CONFIG_T, anki_deck_config_t, config_id);
FIELD(ANKI_DECK_CONFIG_T, anki_deck_config_t, last_day_studied);
FIELD(ANKI_DECK_CONFIG_T, anki_deck_config_t, new_studied);
FIELD(ANKI_DECK_CONFIG_T, anki_deck_config_t, review_studied);
FIELD(ANKI_DECK_CONFIG_T, anki_deck_config_t, milliseconds_studied);

TYPE(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t);
FIELD(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t, black_pulses);
FIELD(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t, light_halves);
FIELD(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t, dark_halves);
FIELD(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t, groups);
FIELD(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t, tile_edge);
FIELD(GRAY_RECOVERY_TUNING_T, gray_recovery_tuning_t, keep_paths);

TYPE(DISPLAY_CONFIG_T, display_config_t);
FIELD(DISPLAY_CONFIG_T, display_config_t, mode);
FIELD(DISPLAY_CONFIG_T, display_config_t, dither_black_pulses);
FIELD(DISPLAY_CONFIG_T, display_config_t, dither_white_pulses);
FIELD(DISPLAY_CONFIG_T, display_config_t, show_fps);
FIELD(DISPLAY_CONFIG_T, display_config_t, border);
FIELD(DISPLAY_CONFIG_T, display_config_t, graphics);
FIELD(DISPLAY_CONFIG_T, display_config_t, scene_refresh);
FIELD(DISPLAY_CONFIG_T, display_config_t, custom_saved);
FIELD(DISPLAY_CONFIG_T, display_config_t, custom_base);
FIELD(DISPLAY_CONFIG_T, display_config_t, custom);

TYPE(GAME_VIDEO_T, game_video_t);
FIELD(GAME_VIDEO_T, game_video_t, overrides);
FIELD(GAME_VIDEO_T, game_video_t, mode);
FIELD(GAME_VIDEO_T, game_video_t, border);
FIELD(GAME_VIDEO_T, game_video_t, graphics);
FIELD(GAME_VIDEO_T, game_video_t, scene_refresh);

TYPE(DISPLAY_PRESET_T, display_preset_t);
FIELD(DISPLAY_PRESET_T, display_preset_t, mode);
FIELD(DISPLAY_PRESET_T, display_preset_t, name);
FIELD(DISPLAY_PRESET_T, display_preset_t, black_pulses);
FIELD(DISPLAY_PRESET_T, display_preset_t, white_pulses);
FIELD(DISPLAY_PRESET_T, display_preset_t, gray);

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

TYPE(INK_FONT_T, ink_font_t);
FIELD(INK_FONT_T, ink_font_t, file);
FIELD(INK_FONT_T, ink_font_t, index);
FIELD(INK_FONT_T, ink_font_t, count);
FIELD(INK_FONT_T, ink_font_t, size);
FIELD(INK_FONT_T, ink_font_t, file_size);
FIELD(INK_FONT_T, ink_font_t, directory);

TYPE(LATEST_FRAME_T, latest_frame_t);
FIELD(LATEST_FRAME_T, latest_frame_t, pixels);
FIELD(LATEST_FRAME_T, latest_frame_t, middle);
FIELD(LATEST_FRAME_T, latest_frame_t, front);
FIELD(LATEST_FRAME_T, latest_frame_t, back);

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
CONSTANT(WS154_BATTERY_LATCH);
CONSTANT(ESP_RST_SW);
#endif
