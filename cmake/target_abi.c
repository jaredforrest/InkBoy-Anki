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

TYPE(FSRS_MEMORY_T, fsrs_memory_t);
FIELD(FSRS_MEMORY_T, fsrs_memory_t, stability);
FIELD(FSRS_MEMORY_T, fsrs_memory_t, difficulty);

TYPE(GAME_ENTRY_T, game_entry_t);
FIELD(GAME_ENTRY_T, game_entry_t, name);

TYPE(GRAY_DOSES_T, gray_doses_t);
FIELD(GRAY_DOSES_T, gray_doses_t, launched);
FIELD(GRAY_DOSES_T, gray_doses_t, released);
FIELD(GRAY_DOSES_T, gray_doses_t, returning);
FIELD(GRAY_DOSES_T, gray_doses_t, black);
FIELD(GRAY_DOSES_T, gray_doses_t, light_halves);
FIELD(GRAY_DOSES_T, gray_doses_t, dark_halves);

TYPE(GRAY_SCANS_T, gray_scans_t);
FIELD(GRAY_SCANS_T, gray_scans_t, black);
FIELD(GRAY_SCANS_T, gray_scans_t, white);
FIELD(GRAY_SCANS_T, gray_scans_t, follow_black);
FIELD(GRAY_SCANS_T, gray_scans_t, follow_white);

TYPE(GRAY_CONFIG_T, gray_config_t);
FIELD(GRAY_CONFIG_T, gray_config_t, version);
FIELD(GRAY_CONFIG_T, gray_config_t, dose);
FIELD(GRAY_CONFIG_T, gray_config_t, retarget_gain);
FIELD(GRAY_CONFIG_T, gray_config_t, scan_policy);

TYPE(GRAY_ADAPTIVE_T, gray_adaptive_t);
FIELD(GRAY_ADAPTIVE_T, gray_adaptive_t, history_mode);
FIELD(GRAY_ADAPTIVE_T, gray_adaptive_t, weak_wl);
FIELD(GRAY_ADAPTIVE_T, gray_adaptive_t, return_delta);
FIELD(GRAY_ADAPTIVE_T, gray_adaptive_t, reverse_percent);

TYPE(GRAY_HISTORY_T, gray_history_t);
FIELD(GRAY_HISTORY_T, gray_history_t, origin);
FIELD(GRAY_HISTORY_T, gray_history_t, black_steps);
FIELD(GRAY_HISTORY_T, gray_history_t, white_steps);

TYPE(GRAY_PLAN_T, gray_plan_t);
FIELD(GRAY_PLAN_T, gray_plan_t, pixel);
FIELD(GRAY_PLAN_T, gray_plan_t, active);
FIELD(GRAY_PLAN_T, gray_plan_t, previous_binary);
FIELD(GRAY_PLAN_T, gray_plan_t, previous_game);
FIELD(GRAY_PLAN_T, gray_plan_t, pending);
FIELD(GRAY_PLAN_T, gray_plan_t, config);
FIELD(GRAY_PLAN_T, gray_plan_t, had_game);
FIELD(GRAY_PLAN_T, gray_plan_t, view);
FIELD(GRAY_PLAN_T, gray_plan_t, had_view);
FIELD(GRAY_PLAN_T, gray_plan_t, history);
FIELD(GRAY_PLAN_T, gray_plan_t, history_mode);
FIELD(GRAY_PLAN_T, gray_plan_t, history_returns);
FIELD(GRAY_PLAN_T, gray_plan_t, history_reversals);
FIELD(GRAY_PLAN_T, gray_plan_t, adaptive);
FIELD(GRAY_PLAN_T, gray_plan_t, adaptive_configured);
FIELD(GRAY_PLAN_T, gray_plan_t, weak_wl);

TYPE(GRAY_PROFILE_T, gray_profile_t);
FIELD(GRAY_PROFILE_T, gray_profile_t, version);
FIELD(GRAY_PROFILE_T, gray_profile_t, tuning);
FIELD(GRAY_PROFILE_T, gray_profile_t, strength);
FIELD(GRAY_PROFILE_T, gray_profile_t, immediate);
FIELD(GRAY_PROFILE_T, gray_profile_t, holds_lo);
FIELD(GRAY_PROFILE_T, gray_profile_t, holds_hi);
FIELD(GRAY_PROFILE_T, gray_profile_t, adaptive);

TYPE(LOCAL_CONFIG_T, local_config_t);
FIELD(LOCAL_CONFIG_T, local_config_t, ssid);
FIELD(LOCAL_CONFIG_T, local_config_t, password);
FIELD(LOCAL_CONFIG_T, local_config_t, key);
FIELD(LOCAL_CONFIG_T, local_config_t, timezone);

TYPE(PRESET_ENTRY_T, preset_entry_t);
FIELD(PRESET_ENTRY_T, preset_entry_t, file);
FIELD(PRESET_ENTRY_T, preset_entry_t, name);

TYPE(PROTO_READER_T, proto_reader_t);
FIELD(PROTO_READER_T, proto_reader_t, cursor);
FIELD(PROTO_READER_T, proto_reader_t, end);

TYPE(PROTO_FIELD_T, proto_field_t);
FIELD(PROTO_FIELD_T, proto_field_t, field);
FIELD(PROTO_FIELD_T, proto_field_t, wire);
FIELD(PROTO_FIELD_T, proto_field_t, integer);
FIELD(PROTO_FIELD_T, proto_field_t, bytes);
FIELD(PROTO_FIELD_T, proto_field_t, length);

TYPE(ANKI_REVIEW_CONTROLS_T, anki_review_controls_t);
FIELD(ANKI_REVIEW_CONTROLS_T, anki_review_controls_t, answer);
FIELD(ANKI_REVIEW_CONTROLS_T, anki_review_controls_t, page);
FIELD(ANKI_REVIEW_CONTROLS_T, anki_review_controls_t, pages);
FIELD(ANKI_REVIEW_CONTROLS_T, anki_review_controls_t, rating);
FIELD(ANKI_REVIEW_CONTROLS_T, anki_review_controls_t, clicks);
FIELD(ANKI_REVIEW_CONTROLS_T, anki_review_controls_t, deadline);

TYPE(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, weights);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, desired_retention);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, maximum_interval);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, learning_steps);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, relearning_steps);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, learning_count);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, relearning_count);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, leech_threshold);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, allow_short_term);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, fsrs_enabled);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, initial_ease);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, hard_multiplier);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, easy_multiplier);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, lapse_multiplier);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, interval_multiplier);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, graduating_good);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, graduating_easy);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, minimum_lapse_interval);
FIELD(ANKI_SCHEDULE_CONFIG_T, anki_schedule_config_t, leech_suspend);

TYPE(ANKI_SCHEDULED_CARD_T, anki_scheduled_card_t);
FIELD(ANKI_SCHEDULED_CARD_T, anki_scheduled_card_t, type);
FIELD(ANKI_SCHEDULED_CARD_T, anki_scheduled_card_t, queue);
FIELD(ANKI_SCHEDULED_CARD_T, anki_scheduled_card_t, due);
FIELD(ANKI_SCHEDULED_CARD_T, anki_scheduled_card_t, interval);
FIELD(ANKI_SCHEDULED_CARD_T, anki_scheduled_card_t, ease);
FIELD(ANKI_SCHEDULED_CARD_T, anki_scheduled_card_t, reps);
FIELD(ANKI_SCHEDULED_CARD_T, anki_scheduled_card_t, lapses);
FIELD(ANKI_SCHEDULED_CARD_T, anki_scheduled_card_t, remaining);
FIELD(ANKI_SCHEDULED_CARD_T, anki_scheduled_card_t, has_memory);
FIELD(ANKI_SCHEDULED_CARD_T, anki_scheduled_card_t, memory);

TYPE(ANKI_SCHEDULE_TIME_T, anki_schedule_time_t);
FIELD(ANKI_SCHEDULE_TIME_T, anki_schedule_time_t, now);
FIELD(ANKI_SCHEDULE_TIME_T, anki_schedule_time_t, today);
FIELD(ANKI_SCHEDULE_TIME_T, anki_schedule_time_t, seconds_until_rollover);
FIELD(ANKI_SCHEDULE_TIME_T, anki_schedule_time_t, elapsed_days);

TYPE(ANKI_REVIEW_RESULT_T, anki_review_result_t);
FIELD(ANKI_REVIEW_RESULT_T, anki_review_result_t, card);
FIELD(ANKI_REVIEW_RESULT_T, anki_review_result_t, interval);
FIELD(ANKI_REVIEW_RESULT_T, anki_review_result_t, last_interval);
FIELD(ANKI_REVIEW_RESULT_T, anki_review_result_t, review_kind);
FIELD(ANKI_REVIEW_RESULT_T, anki_review_result_t, factor);
FIELD(ANKI_REVIEW_RESULT_T, anki_review_result_t, delay_seconds);
FIELD(ANKI_REVIEW_RESULT_T, anki_review_result_t, leech);

TYPE(ANKI_STUDY_SESSION_T, anki_study_session_t);
FIELD(ANKI_STUDY_SESSION_T, anki_study_session_t, db);
FIELD(ANKI_STUDY_SESSION_T, anki_study_session_t, pending);
FIELD(ANKI_STUDY_SESSION_T, anki_study_session_t, time);
FIELD(ANKI_STUDY_SESSION_T, anki_study_session_t, offset_minutes_west);

TYPE(ANKI_SYNC_CLIENT_T, anki_sync_client_t);
FIELD(ANKI_SYNC_CLIENT_T, anki_sync_client_t, transport);
FIELD(ANKI_SYNC_CLIENT_T, anki_sync_client_t, key);
FIELD(ANKI_SYNC_CLIENT_T, anki_sync_client_t, session);

TYPE(ANKI_TRANSPORT_T, anki_transport_t);
FIELD(ANKI_TRANSPORT_T, anki_transport_t, context);
FIELD(ANKI_TRANSPORT_T, anki_transport_t, open);
FIELD(ANKI_TRANSPORT_T, anki_transport_t, read);
FIELD(ANKI_TRANSPORT_T, anki_transport_t, close);

TYPE(ZSTD_INBUFFER, ZSTD_inBuffer);
FIELD(ZSTD_INBUFFER, ZSTD_inBuffer, src);
FIELD(ZSTD_INBUFFER, ZSTD_inBuffer, size);
FIELD(ZSTD_INBUFFER, ZSTD_inBuffer, pos);

TYPE(ZSTD_OUTBUFFER, ZSTD_outBuffer);
FIELD(ZSTD_OUTBUFFER, ZSTD_outBuffer, dst);
FIELD(ZSTD_OUTBUFFER, ZSTD_outBuffer, size);
FIELD(ZSTD_OUTBUFFER, ZSTD_outBuffer, pos);

TYPE(ANKI_ESP_CONTEXT_T, anki_esp_context_t);
FIELD(ANKI_ESP_CONTEXT_T, anki_esp_context_t, endpoint);
FIELD(ANKI_ESP_CONTEXT_T, anki_esp_context_t, client);
FIELD(ANKI_ESP_CONTEXT_T, anki_esp_context_t, redirect);
FIELD(ANKI_ESP_CONTEXT_T, anki_esp_context_t, active_endpoint);

TYPE(GAME_VIEW_T, game_view_t);
FIELD(GAME_VIEW_T, game_view_t, x);
FIELD(GAME_VIEW_T, game_view_t, y);
FIELD(GAME_VIEW_T, game_view_t, width);
FIELD(GAME_VIEW_T, game_view_t, height);

TYPE(DRIVE_COUNTERS_T, drive_counters_t);
FIELD(DRIVE_COUNTERS_T, drive_counters_t, target);
FIELD(DRIVE_COUNTERS_T, drive_counters_t, count);
FIELD(DRIVE_COUNTERS_T, drive_counters_t, pending_pixels);

TYPE(SQLITE3_IO_METHODS, sqlite3_io_methods);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, iVersion);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, xClose);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, xRead);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, xWrite);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, xTruncate);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, xSync);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, xFileSize);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, xLock);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, xUnlock);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, xCheckReservedLock);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, xFileControl);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, xSectorSize);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, xDeviceCharacteristics);
FIELD(SQLITE3_IO_METHODS, sqlite3_io_methods, xShmMap);

TYPE(SQLITE3_VFS, sqlite3_vfs);
FIELD(SQLITE3_VFS, sqlite3_vfs, iVersion);
FIELD(SQLITE3_VFS, sqlite3_vfs, szOsFile);
FIELD(SQLITE3_VFS, sqlite3_vfs, mxPathname);
FIELD(SQLITE3_VFS, sqlite3_vfs, pNext);
FIELD(SQLITE3_VFS, sqlite3_vfs, zName);
FIELD(SQLITE3_VFS, sqlite3_vfs, pAppData);
FIELD(SQLITE3_VFS, sqlite3_vfs, xOpen);
FIELD(SQLITE3_VFS, sqlite3_vfs, xDelete);
FIELD(SQLITE3_VFS, sqlite3_vfs, xAccess);
FIELD(SQLITE3_VFS, sqlite3_vfs, xFullPathname);
FIELD(SQLITE3_VFS, sqlite3_vfs, xDlOpen);
FIELD(SQLITE3_VFS, sqlite3_vfs, xRandomness);
FIELD(SQLITE3_VFS, sqlite3_vfs, xSleep);
FIELD(SQLITE3_VFS, sqlite3_vfs, xCurrentTime);
FIELD(SQLITE3_VFS, sqlite3_vfs, xGetLastError);

TYPE(SQLITE3_MEM_METHODS, sqlite3_mem_methods);
FIELD(SQLITE3_MEM_METHODS, sqlite3_mem_methods, xMalloc);
FIELD(SQLITE3_MEM_METHODS, sqlite3_mem_methods, xFree);
FIELD(SQLITE3_MEM_METHODS, sqlite3_mem_methods, xRealloc);
FIELD(SQLITE3_MEM_METHODS, sqlite3_mem_methods, xSize);
FIELD(SQLITE3_MEM_METHODS, sqlite3_mem_methods, xRoundup);
FIELD(SQLITE3_MEM_METHODS, sqlite3_mem_methods, xInit);
FIELD(SQLITE3_MEM_METHODS, sqlite3_mem_methods, xShutdown);
FIELD(SQLITE3_MEM_METHODS, sqlite3_mem_methods, pAppData);

#include <dirent.h>
#include <sys/stat.h>
#include "nvs.h"
#include "esp_log.h"
#include "freertos/FreeRTOS.h"
#include "controller.h"
#include "input.h"
#include "game_audio.h"

CONSTANT(EEXIST);
TYPE(MODE_T, mode_t);
FIELD(DIRENT, struct dirent, d_name);
ABI(DIRENT_NAME_CAPACITY, sizeof(((struct dirent *)0)->d_name));
CONSTANT(MALLOC_CAP_8BIT);
CONSTANT(MALLOC_CAP_INTERNAL);
CONSTANT(MALLOC_CAP_SPIRAM);
CONSTANT(ESP_ERR_NO_MEM);
CONSTANT(ESP_ERR_INVALID_ARG);
CONSTANT(ESP_ERR_INVALID_STATE);
CONSTANT(ESP_ERR_INVALID_SIZE);
CONSTANT(ESP_ERR_NOT_FOUND);
CONSTANT(ESP_ERR_NOT_SUPPORTED);
CONSTANT(ESP_ERR_TIMEOUT);
CONSTANT(ESP_ERR_INVALID_CRC);
CONSTANT(ESP_ERR_NVS_NOT_FOUND);
CONSTANT(NVS_READONLY);
CONSTANT(NVS_READWRITE);
CONSTANT(ESP_LOG_ERROR);
CONSTANT(ESP_LOG_WARN);
CONSTANT(ESP_LOG_INFO);
CONSTANT(GPIO_MODE_OUTPUT);
CONSTANT(GPIO_PULLUP_ENABLE);
CONSTANT(GPIO_PULLDOWN_DISABLE);
CONSTANT(GPIO_INTR_DISABLE);
CONSTANT(configTICK_RATE_HZ);
CONSTANT(DISPLAY_DITHERED);
CONSTANT(DISPLAY_GRAYSCALE);
CONSTANT(DISPLAY_STANDARD);
CONSTANT(GAME_AUDIO_BLOCK_SAMPLES);
CONSTANT(SQLITE_CONFIG_MALLOC);
CONSTANT(SQLITE_OPEN_READONLY);
CONSTANT(SQLITE_OPEN_MAIN_DB);
CONSTANT(SQLITE_IOCAP_IMMUTABLE);
CONSTANT(SQLITE_ACCESS_READWRITE);
CONSTANT(ZSTD_d_windowLogMax);

#include "game_audio_sdk.h"
#include "gray_parallel_bridge.h"
TYPE(AUDIO_BLOCK_T, audio_block_t);
FIELD(AUDIO_BLOCK_T, audio_block_t, count);
FIELD(AUDIO_BLOCK_T, audio_block_t, nonzero_count);
FIELD(AUDIO_BLOCK_T, audio_block_t, generation);
FIELD(AUDIO_BLOCK_T, audio_block_t, samples);
TYPE(TARGET_POLICY_T, target_policy_t);
FIELD(TARGET_POLICY_T, target_policy_t, config);
FIELD(TARGET_POLICY_T, target_policy_t, adaptive);
FIELD(TARGET_POLICY_T, target_policy_t, adaptive_configured);
FIELD(TARGET_POLICY_T, target_policy_t, weak_enabled);
FIELD(TARGET_POLICY_T, target_policy_t, origin_targets);
FIELD(TARGET_POLICY_T, target_policy_t, budget);
FIELD(TARGET_POLICY_T, target_policy_t, scaled);
TYPE(PARALLEL_RESULT_T, parallel_result_t);
FIELD(PARALLEL_RESULT_T, parallel_result_t, pending_delta);
FIELD(PARALLEL_RESULT_T, parallel_result_t, returns);
FIELD(PARALLEL_RESULT_T, parallel_result_t, reversals);
FIELD(PARALLEL_RESULT_T, parallel_result_t, active_count);
TYPE(PARALLEL_JOB_T, parallel_job_t);
FIELD(PARALLEL_JOB_T, parallel_job_t, plan);
FIELD(PARALLEL_JOB_T, parallel_job_t, binary);
FIELD(PARALLEL_JOB_T, parallel_job_t, game);
FIELD(PARALLEL_JOB_T, parallel_job_t, follow_black_in);
FIELD(PARALLEL_JOB_T, parallel_job_t, follow_white_in);
FIELD(PARALLEL_JOB_T, parallel_job_t, black_out);
FIELD(PARALLEL_JOB_T, parallel_job_t, white_out);
FIELD(PARALLEL_JOB_T, parallel_job_t, follow_black_out);
FIELD(PARALLEL_JOB_T, parallel_job_t, follow_white_out);
FIELD(PARALLEL_JOB_T, parallel_job_t, black_in);
FIELD(PARALLEL_JOB_T, parallel_job_t, white_in);
FIELD(PARALLEL_JOB_T, parallel_job_t, hold_mask);
FIELD(PARALLEL_JOB_T, parallel_job_t, do_target);
FIELD(PARALLEL_JOB_T, parallel_job_t, do_masks);
FIELD(PARALLEL_JOB_T, parallel_job_t, do_complete);

/* Rust owns the SQLite VFS subclass and only reads the cJSON list prefix. */
TYPE(SQLITE_FILE, sqlite3_file);
FIELD(SQLITE_FILE, sqlite3_file, pMethods);
FIELD(CJSON, cJSON, next);
FIELD(CJSON, cJSON, prev);
FIELD(CJSON, cJSON, child);
TYPE(GRAY_PIXEL_T, gray_pixel_t);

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
