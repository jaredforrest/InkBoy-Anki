//! Fail compilation before linking if native assumptions cease to hold.
use super::Probe;
pub(super) fn validate(p: &mut Probe) {
    for (ty, size) in [
        ("portMUX_TYPE", 8),
        ("esp_http_client_method_t", 4),
        ("esp_http_client_event_id_t", 4),
        ("time_t", 8),
        ("struct timeval", 16),
        ("i2c_master_bus_config_t", 32),
        ("i2c_device_config_t", 20),
    ] {
        p.emit("SIZE_IS", &format!("{ty}, {size}"));
    }
    p.emit("ALIGN_IS", "portMUX_TYPE, 4");
    for (ty, field, offset) in [
        ("portMUX_TYPE", "owner", 0),
        ("portMUX_TYPE", "count", 4),
        ("struct timeval", "tv_usec", 8),
        ("i2c_master_bus_config_t", "sda_io_num", 4),
        ("i2c_master_bus_config_t", "scl_io_num", 8),
        ("i2c_master_bus_config_t", "clk_source", 12),
        ("i2c_master_bus_config_t", "glitch_ignore_cnt", 16),
        ("i2c_master_bus_config_t", "flags", 28),
        ("i2c_device_config_t", "device_address", 4),
        ("i2c_device_config_t", "scl_speed_hz", 8),
    ] {
        p.emit("OFFSET_IS", &format!("{ty}, {field}, {offset}"));
    }
    for (field, width) in [("ssid", 32), ("password", 64)] {
        p.emit("WIDTH_IS", &format!("wifi_config_t, sta.{field}, {width}"));
    }
    for (name, value) in [
        ("SPINLOCK_FREE", 0xb33fffffi64),
        ("portMUX_NO_TIMEOUT", -1),
        ("tskNO_AFFINITY", 0x7fffffff),
    ] {
        p.emit("VALUE_IS", &format!("{name}, {value}"));
    }
    http(p);
}

fn http(p: &mut Probe) {
    let client = "esp_http_client_handle_t";
    for (name, result, args) in [
        ("init", client, "const esp_http_client_config_t *".into()),
        (
            "set_header",
            "esp_err_t",
            format!("{client}, const char *, const char *"),
        ),
        ("open", "esp_err_t", format!("{client}, int")),
        ("write", "int", format!("{client}, const char *, int")),
        ("fetch_headers", "int64_t", client.into()),
        ("get_status_code", "int", client.into()),
        ("read", "int", format!("{client}, char *, int")),
        ("is_complete_data_received", "bool", client.into()),
        ("cleanup", "esp_err_t", client.into()),
    ] {
        p.emit(
            "SIGNATURE",
            &format!("esp_http_client_{name}, {result} (*)({args})"),
        );
    }
    p.emit("SIGNATURE", "esp_crt_bundle_attach, esp_err_t (*)(void *)");
}
