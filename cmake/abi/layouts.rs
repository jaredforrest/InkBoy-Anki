//! SDK structures and calls inspected by the native target compiler.
use super::Probe;
pub(super) fn device_layouts(p: &mut Probe) {
    p.includes("gb_video fast_display");
    p.layout(
        "GPIO_CONFIG_T",
        "gpio_config_t",
        "pin_bit_mask mode pull_up_en pull_down_en intr_type",
    );
    p.layout(
        "ESP_PM_CONFIG_T",
        "esp_pm_config_t",
        "max_freq_mhz min_freq_mhz light_sleep_enable",
    );
    p.layout(
        "WS154_IDLE_CONFIG_T",
        "ws154_idle_config_t",
        "held held_count latch backstop_us user can_sleep arm idle woken wait poll asleep
        waking",
    );
    p.layout(
        "WS154_IDLE_RESULT_T",
        "ws154_idle_result_t",
        "tried slept polled error restored began_us",
    );
    p.layout(
        "GRAY_RECOVERY_TUNING_T",
        "gray_recovery_tuning_t",
        "black_pulses light_halves dark_halves groups tile_edge keep_paths",
    );
    p.layout(
        "EPD_PRESENT_MODE_T",
        "epd_present_mode_t",
        "mode dither_black dither_white",
    );
    p.layout(
        "EPD_PRESENT_CONFIG_T",
        "epd_present_config_t",
        "frame mode on_fail log_tag",
    );
    p.layout(
        "EPD_PRESENT_T",
        "epd_present_t",
        "config display analog mode dither_black dither_white updates settling last_drive
        gray_source gray_view",
    );
    p.layout(
        "SSD1681_TIMING_T",
        "ssd1681_timing_t",
        "busy_us activation_us upload_us upload_bytes",
    );
    p.layout("GB_VIDEO", "gb_video_t", "previous valid");
}
pub(super) fn tinyusb(p: &mut Probe) {
    p.includes("ws154_pins esp_system sdmmc_cmd tinyusb tinyusb_default_config tinyusb_msc");
    p.layout("USB", "tinyusb_config_t", "port event_cb");
    p.layout("MSC", "tinyusb_msc_storage_config_t", "mount_point");
    p.layout("SD_CARD", "sdmmc_card_t", "");
    p.offsets("USB_EVENT", "tinyusb_event_t", "id");
    p.offsets("MSC_EVENT", "tinyusb_msc_event_t", "id mount_point");
    p.constants(
        "TINYUSB_PORT_FULL_SPEED_0 TINYUSB_DEFAULT_TASK_PRIO TINYUSB_DEFAULT_TASK_AFFINITY
        TINYUSB_EVENT_ATTACHED TINYUSB_EVENT_DETACHED
        TINYUSB_MSC_STORAGE_MOUNT_USB TINYUSB_MSC_EVENT_MOUNT_COMPLETE
        TINYUSB_MSC_EVENT_FORMAT_REQUIRED ESP_PM_CPU_FREQ_MAX ESP_RST_SW",
    );
}
pub(super) fn bluetooth(p: &mut Probe) {
    p.includes("esp_bt esp_bt_main esp_gap_ble_api");
    p.layout("BT", "esp_bt_controller_config_t", "");
    p.constants("ESP_GAP_BLE_SCAN_PARAM_SET_COMPLETE_EVT ESP_GAP_BLE_SCAN_RESULT_EVT");
}
pub(super) fn application_layouts(p: &mut Probe) {
    p.includes("gb_emulator");
    p.layout("GAME_ENTRY_T", "game_entry_t", "name");
    p.layout(
        "GRAY_DOSES_T",
        "gray_doses_t",
        "launched released returning black light_halves dark_halves",
    );
    p.layout(
        "GRAY_SCANS_T",
        "gray_scans_t",
        "black white follow_black follow_white",
    );
    p.layout(
        "GRAY_CONFIG_T",
        "gray_config_t",
        "version dose retarget_gain scan_policy",
    );
    p.layout(
        "GRAY_ADAPTIVE_T",
        "gray_adaptive_t",
        "history_mode weak_wl return_delta reverse_percent",
    );
    p.layout(
        "GRAY_HISTORY_T",
        "gray_history_t",
        "origin black_steps white_steps",
    );
    p.layout(
        "GRAY_PLAN_T",
        "gray_plan_t",
        "pixel active previous_binary previous_game pending config had_game view had_view
        history history_mode history_returns history_reversals adaptive
        adaptive_configured weak_wl",
    );
    p.layout(
        "GRAY_PROFILE_T",
        "gray_profile_t",
        "version tuning strength immediate holds_lo holds_hi adaptive",
    );
    p.layout("ZSTD_INBUFFER", "ZSTD_inBuffer", "src size pos");
    p.layout("ZSTD_OUTBUFFER", "ZSTD_outBuffer", "dst size pos");
    p.layout("GAME_VIEW_T", "game_view_t", "x y width height");
    p.layout(
        "DRIVE_COUNTERS_T",
        "drive_counters_t",
        "target count pending_pixels",
    );
    p.layout(
        "GB_DIAG",
        "gb_emulator_diagnostics_t",
        "error error_argument error_pc ignored_io_reads ignored_io_writes
        first_ignored_io_address first_ignored_io_pc",
    );
    p.constants("GB_AUDIO_FRAME_SAMPLES_MAX GAME_CATALOG_MAX GB_PACKED_BYTES");
}
