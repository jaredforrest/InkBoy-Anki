#pragma once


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













TYPE(ZSTD_INBUFFER, ZSTD_inBuffer);
FIELD(ZSTD_INBUFFER, ZSTD_inBuffer, src);
FIELD(ZSTD_INBUFFER, ZSTD_inBuffer, size);
FIELD(ZSTD_INBUFFER, ZSTD_inBuffer, pos);

TYPE(ZSTD_OUTBUFFER, ZSTD_outBuffer);
FIELD(ZSTD_OUTBUFFER, ZSTD_outBuffer, dst);
FIELD(ZSTD_OUTBUFFER, ZSTD_outBuffer, size);
FIELD(ZSTD_OUTBUFFER, ZSTD_outBuffer, pos);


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
