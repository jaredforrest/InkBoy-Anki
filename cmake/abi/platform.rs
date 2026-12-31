//! Native scalar widths, storage layouts and SDK service constants.
use super::Probe;
pub(super) fn platform_types(p: &mut Probe) {
    p.includes("dirent sys/stat nvs esp_log freertos/FreeRTOS game_audio driver/sdmmc_host esp_vfs_fat sdmmc_cmd \
        ws154_pins");
    p.layout(
        "SQLITE3_IO_METHODS",
        "sqlite3_io_methods",
        "iVersion xClose xRead xWrite xTruncate xSync xFileSize xLock xUnlock
        xCheckReservedLock xFileControl xSectorSize xDeviceCharacteristics xShmMap",
    );
    p.layout(
        "SQLITE3_VFS",
        "sqlite3_vfs",
        "iVersion szOsFile mxPathname pNext zName pAppData xOpen xDelete xAccess
        xFullPathname xDlOpen xRandomness xSleep xCurrentTime xGetLastError",
    );
    p.layout(
        "SQLITE3_MEM_METHODS",
        "sqlite3_mem_methods",
        "xMalloc xFree xRealloc xSize xRoundup xInit xShutdown pAppData",
    );
    p.layout("MODE_T", "mode_t", "");
    p.offsets("DIRENT", "struct dirent", "d_name");
    p.layout("SQLITE_FILE", "sqlite3_file", "pMethods");
    p.offsets("CJSON", "cJSON", "next prev child");
    p.layout("GRAY_PIXEL_T", "gray_pixel_t", "");
    p.layout("STAT", "struct stat", "st_mode st_size");
    p.layout("FAT", "esp_vfs_fat_sdmmc_mount_config_t", "max_files");
    p.layout(
        "SLOT",
        "sdmmc_slot_config_t",
        "clk cmd d0 d1 d2 d3 d4 d5 d6 d7 cd wp width flags",
    );
    p.layout(
        "SD",
        "sdmmc_host_t",
        "flags slot max_freq_khz io_voltage driver_strength current_limit init
        set_bus_width get_bus_width set_bus_ddr_mode set_card_clk
        set_cclk_always_on do_transaction deinit_p io_int_enable io_int_wait
        command_timeout_ms get_real_freq input_delay_phase set_input_delay
        set_input_delayline unaligned_multi_block_rw_max_chunk_size
        dma_aligned_buffer pwr_ctrl_handle check_buffer_alignment
        is_slot_set_to_uhs1",
    );
    p.constants(
        "EEXIST MALLOC_CAP_8BIT MALLOC_CAP_INTERNAL MALLOC_CAP_SPIRAM ESP_ERR_NO_MEM
        ESP_ERR_INVALID_ARG ESP_ERR_INVALID_STATE ESP_ERR_INVALID_SIZE
        ESP_ERR_NOT_FOUND ESP_ERR_NOT_SUPPORTED ESP_ERR_TIMEOUT
        ESP_ERR_INVALID_CRC ESP_ERR_NVS_NOT_FOUND NVS_READONLY NVS_READWRITE
        ESP_LOG_ERROR ESP_LOG_WARN ESP_LOG_INFO GPIO_MODE_OUTPUT
        GPIO_PULLUP_ENABLE GPIO_PULLDOWN_DISABLE GPIO_INTR_DISABLE
        configTICK_RATE_HZ DISPLAY_DITHERED DISPLAY_GRAYSCALE DISPLAY_STANDARD
        GAME_AUDIO_BLOCK_SAMPLES SQLITE_CONFIG_MALLOC SQLITE_OPEN_READONLY
        SQLITE_OPEN_MAIN_DB SQLITE_IOCAP_IMMUTABLE SQLITE_ACCESS_READWRITE
        ZSTD_d_windowLogMax S_IFMT S_IFREG WS154_SD_CLK WS154_SD_CMD WS154_SD_D0
        SDMMC_HOST_SLOT_1 SDMMC_FREQ_DEFAULT SDMMC_DRIVER_STRENGTH_B
        SDMMC_CURRENT_LIMIT_200MA SDMMC_DELAY_PHASE_0",
    );
}
pub(super) fn signatures(p: &mut Probe) {
    p.includes("math stdlib string esp_sleep esp_system esp_timer driver/rtc_io esp_wifi freertos/task freertos/queue \
        driver/usb_serial_jtag");
    p.layout("GPIO_NUM_T", "gpio_num_t", "");
    p.layout("TICK_TYPE_T", "TickType_t", "");
    p.layout("NVS_HANDLE_T", "nvs_handle_t", "");
    p.layout("NVS_OPEN_MODE_T", "nvs_open_mode_t", "");
    p.layout("ESP_ERR_T", "esp_err_t", "");
    p.layout("SQLITE_INT64", "sqlite3_int64", "");
    p.layout("CJSON_BOOL", "cJSON_bool", "");
    p.layout("ZSTD_DPARAMETER", "ZSTD_dParameter", "");
    p.layout(
        "PROBE_JTAG",
        "usb_serial_jtag_driver_config_t",
        "tx_buffer_size rx_buffer_size",
    );
    p.constants("ESP_SLEEP_WAKEUP_GPIO GPIO_INTR_LOW_LEVEL GPIO_INTR_HIGH_LEVEL");
}
pub(super) fn hid(p: &mut Probe) {
    p.includes("esp_hidh");
    p.layout(
        "HID_CONFIG",
        "esp_hidh_config_t",
        "callback event_stack_size callback_arg",
    );
    p.constants(
        "ESP_HIDH_OPEN_EVENT ESP_HIDH_INPUT_EVENT ESP_HIDH_CLOSE_EVENT
        ESP_BLE_SM_AUTHEN_REQ_MODE ESP_BLE_SM_IOCAP_MODE ESP_LE_AUTH_BOND
        ESP_IO_CAP_NONE ESP_HID_TRANSPORT_BLE ESP_GAP_BLE_NC_REQ_EVT
        ESP_GAP_BLE_SEC_REQ_EVT",
    );
}
