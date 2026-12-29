#pragma once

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

#include "gb_emulator.h"
TYPE(GB_DIAG, gb_emulator_diagnostics_t);
FIELD(GB_DIAG, gb_emulator_diagnostics_t, error);
FIELD(GB_DIAG, gb_emulator_diagnostics_t, error_argument);
FIELD(GB_DIAG, gb_emulator_diagnostics_t, error_pc);
FIELD(GB_DIAG, gb_emulator_diagnostics_t, ignored_io_reads);
FIELD(GB_DIAG, gb_emulator_diagnostics_t, ignored_io_writes);
FIELD(GB_DIAG, gb_emulator_diagnostics_t, first_ignored_io_address);
FIELD(GB_DIAG, gb_emulator_diagnostics_t, first_ignored_io_pc);
CONSTANT(GB_AUDIO_FRAME_SAMPLES_MAX);
CONSTANT(GAME_CATALOG_MAX);
CONSTANT(GB_PACKED_BYTES);
