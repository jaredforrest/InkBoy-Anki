//! Nontrivial SDK checks beyond the standard type layouts.
use super::{Probe, layouts};
pub(super) fn inspect(p: &mut Probe) {
    layouts::device_layouts(p);
    p.emit("VALUE_IS", "FAST_DISPLAY_IMAGE_PERIOD_US, 33334");
    p.0.push_str("#ifdef CONFIG_TINYUSB_MSC_ENABLED\n");
    usb(p);
    p.0.push_str("#endif\n");
    layouts::application_layouts(p);
    super::platform::platform_types(p);
    super::audio::inspect(p);
    p.emit("FIELD_WIDTH", "DIRENT_NAME_CAPACITY, struct dirent, d_name");
    let flags =
        ["1BIT", "4BIT", "8BIT", "DDR", "DEINIT_ARG"].map(|flag| format!("SDMMC_HOST_FLAG_{flag}"));
    p.emit("ABI", &format!("SD_FLAGS, {}", flags.join(" | ")));
    super::platform::signatures(p);
    signatures(p);
    p.0.push_str("#if CONFIG_BT_BLE_ENABLED\n");
    bluetooth(p);
    p.0.push_str("#endif\n");
}
fn signatures(p: &mut Probe) {
    for row in include_str!("signatures.tsv").lines() {
        let mut cells = row.split('\t');
        let function = cells.next().unwrap();
        let result = cells.next().unwrap();
        let args = cells.next().unwrap();
        assert!(cells.next().is_none(), "unexpected columns for {function}");
        p.emit("SIGNATURE", &format!("{function}, {result} (*)({args})"));
    }
    // This builtin has an additional GCC attribute. Check assignability.
    p.emit("BUILTIN", "roundf, float, float");
    for ty in ["off_t", "ssize_t"] {
        p.emit("SIGNED_TYPE", ty);
    }
    for ty in ["mode_t", "TickType_t", "nvs_handle_t"] {
        p.emit("UNSIGNED_TYPE", ty);
    }
    p.emit("SIZE_IS", "float, 4");
    p.emit("SIZE_IS", "double, 8");
    p.emit("VALUE_IS", "eIncrement, 2");
    p.emit("VALUE_IS", "queueQUEUE_TYPE_BINARY_SEMAPHORE, 3");
}

fn named_fields(p: &mut Probe, ty: &str, fields: &[(&str, &str)]) {
    for (name, member) in fields {
        p.emit("NAMED_OFFSET", &format!("{name}, {ty}, {member}"));
    }
}
fn usb(p: &mut Probe) {
    layouts::tinyusb(p);
    named_fields(
        p,
        "tinyusb_config_t",
        &[
            ("USB_VBUS", "phy.vbus_monitor_io"),
            ("USB_STACK", "task.size"),
            ("USB_PRIO", "task.priority"),
            ("USB_CORE", "task.xCoreID"),
        ],
    );
    named_fields(
        p,
        "tinyusb_msc_storage_config_t",
        &[
            ("MSC_CARD", "medium.card"),
            ("MSC_BASE", "fat_fs.base_path"),
            ("MSC_PRESERVE", "fat_fs.do_not_format"),
        ],
    );
}
fn bluetooth(p: &mut Probe) {
    layouts::bluetooth(p);
    p.emit(
        "INIT_SECTION",
        "bt, esp_bt_controller_config_t, BT_CONTROLLER_INIT_CONFIG_DEFAULT",
    );
    p.emit("SIZE_IS", "esp_bluedroid_config_t, 2");
    p.emit("SIZE_IS", "esp_ble_scan_params_t, 20");
    p.emit("OFFSET_IS", "esp_ble_scan_params_t, scan_interval, 12");
    p.emit("OFFSET_IS", "esp_ble_scan_params_t, scan_duplicate, 16");
    for (key, value) in [
        ("ESP_BT_MODE_BLE", 1),
        ("ESP_BT_MODE_CLASSIC_BT", 2),
        ("ESP_GAP_SEARCH_INQ_RES_EVT", 0),
        ("ESP_GAP_SEARCH_INQ_CMPL_EVT", 1),
        ("BLE_SCAN_TYPE_ACTIVE", 1),
        ("BLE_ADDR_TYPE_PUBLIC", 0),
        ("BLE_SCAN_FILTER_ALLOW_ALL", 0),
        ("BLE_SCAN_DUPLICATE_ENABLE", 1),
    ] {
        p.emit("VALUE_IS", &format!("{key}, {value}"));
    }
    let ty = "esp_ble_gap_cb_param_t";
    for field in [
        "search_evt",
        "bda",
        "ble_addr_type",
        "rssi",
        "ble_adv",
        "adv_data_len",
        "scan_rsp_len",
    ] {
        p.emit(
            "NAMED_OFFSET",
            &format!("BLE_{field}, {ty}, scan_rst.{field}"),
        );
    }
    named_fields(
        p,
        ty,
        &[
            ("BLE_REQ", "ble_security.ble_req.bd_addr"),
            ("BLE_CONFIRM", "ble_security.key_notif.bd_addr"),
        ],
    );
    super::platform::hid(p);
    named_fields(
        p,
        "esp_hidh_event_data_t",
        &[
            ("HID_DEVICE", "open.dev"),
            ("HID_STATUS", "open.status"),
            ("HID_REPORT", "input.report_id"),
            ("HID_LENGTH", "input.length"),
            ("HID_BYTES", "input.data"),
        ],
    );
}
