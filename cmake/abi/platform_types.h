#pragma once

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

/* Rust uses the legacy SDMMC defaults for the S3 board. */
#include "driver/sdmmc_host.h"
#include "esp_vfs_fat.h"
#include "sdmmc_cmd.h"
#include "ws154_pins.h"
TYPE(STAT, struct stat);
FIELD(STAT, struct stat, st_mode);
FIELD(STAT, struct stat, st_size);
CONSTANT(S_IFMT);
CONSTANT(S_IFREG);
CONSTANT(WS154_SD_CLK);
CONSTANT(WS154_SD_CMD);
CONSTANT(WS154_SD_D0);
CONSTANT(SDMMC_HOST_SLOT_1);
CONSTANT(SDMMC_FREQ_DEFAULT);
CONSTANT(SDMMC_DRIVER_STRENGTH_B);
CONSTANT(SDMMC_CURRENT_LIMIT_200MA);
CONSTANT(SDMMC_DELAY_PHASE_0);
ABI(SD_FLAGS, SDMMC_HOST_FLAG_1BIT | SDMMC_HOST_FLAG_4BIT | SDMMC_HOST_FLAG_8BIT |
    SDMMC_HOST_FLAG_DDR | SDMMC_HOST_FLAG_DEINIT_ARG);
TYPE(FAT, esp_vfs_fat_sdmmc_mount_config_t);
FIELD(FAT, esp_vfs_fat_sdmmc_mount_config_t, max_files);
TYPE(SLOT, sdmmc_slot_config_t);
TYPE(SD, sdmmc_host_t);
FIELD(SLOT, sdmmc_slot_config_t, clk);
FIELD(SLOT, sdmmc_slot_config_t, cmd);
FIELD(SLOT, sdmmc_slot_config_t, d0);
FIELD(SLOT, sdmmc_slot_config_t, d1);
FIELD(SLOT, sdmmc_slot_config_t, d2);
FIELD(SLOT, sdmmc_slot_config_t, d3);
FIELD(SLOT, sdmmc_slot_config_t, d4);
FIELD(SLOT, sdmmc_slot_config_t, d5);
FIELD(SLOT, sdmmc_slot_config_t, d6);
FIELD(SLOT, sdmmc_slot_config_t, d7);
FIELD(SLOT, sdmmc_slot_config_t, cd);
FIELD(SLOT, sdmmc_slot_config_t, wp);
FIELD(SLOT, sdmmc_slot_config_t, width);
FIELD(SLOT, sdmmc_slot_config_t, flags);
FIELD(SD, sdmmc_host_t, flags);
FIELD(SD, sdmmc_host_t, slot);
FIELD(SD, sdmmc_host_t, max_freq_khz);
FIELD(SD, sdmmc_host_t, io_voltage);
FIELD(SD, sdmmc_host_t, driver_strength);
FIELD(SD, sdmmc_host_t, current_limit);
FIELD(SD, sdmmc_host_t, init);
FIELD(SD, sdmmc_host_t, set_bus_width);
FIELD(SD, sdmmc_host_t, get_bus_width);
FIELD(SD, sdmmc_host_t, set_bus_ddr_mode);
FIELD(SD, sdmmc_host_t, set_card_clk);
FIELD(SD, sdmmc_host_t, set_cclk_always_on);
FIELD(SD, sdmmc_host_t, do_transaction);
FIELD(SD, sdmmc_host_t, deinit_p);
FIELD(SD, sdmmc_host_t, io_int_enable);
FIELD(SD, sdmmc_host_t, io_int_wait);
FIELD(SD, sdmmc_host_t, command_timeout_ms);
FIELD(SD, sdmmc_host_t, get_real_freq);
FIELD(SD, sdmmc_host_t, input_delay_phase);
FIELD(SD, sdmmc_host_t, set_input_delay);
FIELD(SD, sdmmc_host_t, set_input_delayline);
FIELD(SD, sdmmc_host_t, unaligned_multi_block_rw_max_chunk_size);
FIELD(SD, sdmmc_host_t, dma_aligned_buffer);
FIELD(SD, sdmmc_host_t, pwr_ctrl_handle);
FIELD(SD, sdmmc_host_t, check_buffer_alignment);
FIELD(SD, sdmmc_host_t, is_slot_set_to_uhs1);
