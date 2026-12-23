#include "game_storage.h"
#include "ws154_pins.h"
#include "rom_file.h"
#include "gb_emulator.h"
#include "driver/sdmmc_host.h"
#include "esp_heap_caps.h"
#include "esp_log.h"
#include "esp_vfs_fat.h"
#include "sdmmc_cmd.h"
#include "save_file.h"
#include "state_file.h"
#include <stdlib.h>
#include <stdio.h>
#include <sys/stat.h>

#define ROOT "/sdcard"
#define ROM_DIR ROOT "/roms"
static sdmmc_card_t *card;
esp_err_t game_storage_mount(void)
{
    if (card) return ESP_OK;
    sdmmc_host_t host = SDMMC_HOST_DEFAULT();
    host.max_freq_khz = SDMMC_FREQ_DEFAULT;
    sdmmc_slot_config_t slot = SDMMC_SLOT_CONFIG_DEFAULT();
    slot.width = 1; slot.clk = WS154_SD_CLK; slot.cmd = WS154_SD_CMD; slot.d0 = WS154_SD_D0;
    const esp_vfs_fat_sdmmc_mount_config_t mount = {
        .format_if_mount_failed = false, .max_files = 3,
    };
    return esp_vfs_fat_sdmmc_mount(ROOT, &host, &slot, &mount, &card);
}

const char *game_storage_root(void)
{
    return ROOT;
}

esp_err_t game_storage_close(void)
{
    if (!card) return ESP_OK;
    esp_err_t error = esp_vfs_fat_sdcard_unmount(ROOT, card);
    if (error == ESP_OK) card = NULL;
    return error;
}

/* Peripheral state and the platform's stat ABI are the hardware boundary. */
bool inkboy_storage_mounted(void) { return card != NULL; }

esp_err_t inkboy_storage_file_info(const char *path, size_t *size)
{
    struct stat info;
    if (stat(path, &info) != 0) return ESP_ERR_NOT_FOUND;
    if (!S_ISREG(info.st_mode) || info.st_size < 0) return ESP_ERR_INVALID_SIZE;
    *size = (size_t)info.st_size;
    return ESP_OK;
}
