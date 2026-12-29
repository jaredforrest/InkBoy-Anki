//! Emit an SDK inspection unit for the actual Xtensa compiler. The object
//! supplies layout metadata and vendor defaults only, never firmware code.
use std::{env, fs, io};
#[path = "abi/checks.rs"]
mod checks;

#[derive(Default)]
struct Probe(String);
impl Probe {
    fn includes(&mut self, names: &str) {
        for name in names.split_whitespace() {
            self.0.push_str(&format!("#include \"{name}.h\"\n"));
        }
    }
    fn emit(&mut self, kind: &str, args: &str) {
        self.0.push_str(&format!("{kind}({args});\n"));
    }
    fn constants(&mut self, items: &str) {
        for name in items.split_whitespace() {
            self.emit("CONSTANT", name);
        }
    }
    fn layout(&mut self, name: &str, ty: &str, fields: &str) {
        self.emit("TYPE", &format!("{name}, {ty}"));
        self.offsets(name, ty, fields);
    }
    fn offsets(&mut self, name: &str, ty: &str, fields: &str) {
        for field in fields.split_whitespace() {
            self.emit("FIELD", &format!("{name}, {ty}, {field}"));
        }
    }
    fn flag(&mut self, key: &str, symbol: &str) {
        self.0.push_str(&format!("#ifdef {key}\n"));
        self.emit("ABI", &format!("{symbol}, 1"));
        self.0.push_str("#else\n");
        self.emit("ABI", &format!("{symbol}, 0"));
        self.0.push_str("#endif\n");
    }
    fn posix(&mut self) {
        self.includes("errno fcntl stddef stdint stdbool stdio sys/types unistd abi/probes");
        self.constants(
            "O_RDONLY O_WRONLY O_CREAT O_EXCL F_OK ENOENT EINTR SEEK_SET SEEK_CUR SEEK_END",
        );
        for (name, ty) in [
            ("OFF_T", "off_t"),
            ("SSIZE_T", "ssize_t"),
            ("LONG", "long"),
            ("INT", "int"),
            ("SIZE_T", "size_t"),
            ("BOOL", "bool"),
            ("POINTER", "void *"),
        ] {
            self.layout(name, ty, "");
        }
    }
    fn application(&mut self) {
        self.includes(
            "driver/gpio esp_pm esp_heap_caps esp_err ws154_power collection deck_config
display_config display_preset epd_present ssd1681_fast font_atlas latest_frame fsrs
game_catalog ../components/esp32-ws154/components/epd_fast/gray_doses gray_plan gray_profile
anki_standalone_ui preset_store protobuf anki_review_controls scheduler study_session sync_client
sync_wire esp_transport game_view drive_counters zstd",
        );
        self.includes(
            "abi/device_layouts abi/application_layouts abi/platform_types abi/signatures",
        );
    }
    fn device(&mut self) {
        self.includes(
            "freertos/FreeRTOS freertos/task ws154_pins driver/i2c_master wired_pad sys/time",
        );
        self.constants(
            "CONFIG_FREERTOS_HZ WS154_BTN_PWR WIRED_PAD_SDA WIRED_PAD_SCL WIRED_PAD_INT
I2C_NUM_1 WS154_I2C_SDA WS154_I2C_SCL WS154_CODEC_RAIL WS154_AMP_ENABLE I2C_CLK_SRC_DEFAULT
I2C_ADDR_BIT_LEN_7",
        );
        self.flag(
            "CONFIG_FREERTOS_CHECK_PORT_CRITICAL_COMPLIANCE",
            "CHECK_CRITICAL",
        );
        self.includes("esp_system gb_emulator");
        self.constants(
            "ESP_RST_PANIC ESP_RST_INT_WDT ESP_RST_TASK_WDT ESP_RST_WDT ESP_RST_BROWNOUT
GB_AUDIO_SAMPLE_RATE WS154_BTN_BOOT WS154_EPD_PWR WS154_EPD_RST WS154_EPD_DC WS154_EPD_CS
WS154_EPD_CLK WS154_EPD_MOSI WS154_BATTERY_LATCH GPIO_MODE_INPUT",
        );
        self.flag("CONFIG_PM_ENABLE", "MENU_SLEEP_ENABLED");
    }
    fn network(&mut self) {
        self.includes("esp_crt_bundle esp_netif_sntp time");
        self.layout("HTTP_CONFIG","esp_http_client_config_t",
"url method timeout_ms disable_auto_redirect crt_bundle_attach buffer_size buffer_size_tx event_handler user_data");
        self.offsets(
            "HTTP_EVENT",
            "esp_http_client_event_t",
            "event_id user_data header_key header_value",
        );
        self.constants("HTTP_EVENT_ON_HEADER HTTP_METHOD_POST CONFIG_LWIP_SNTP_MAX_SERVERS IP_EVENT_STA_GOT_IP");
        self.layout(
            "SNTP_CONFIG",
            "esp_sntp_config_t",
            "servers ip_event_to_renew",
        );
        self.layout("LOCAL_TM", "struct tm", "tm_year tm_yday tm_hour tm_min");
        self.layout(
            "WIFI_INIT",
            "wifi_init_config_t",
            "osi_funcs wpa_crypto_funcs",
        );
        self.layout("WIFI_HOOKS", "wpa_crypto_funcs_t", "");
        self.layout("WIFI_STATION", "wifi_config_t", "sta");
        for field in ["ssid", "password"] {
            self.emit(
                "ABI",
                &format!(
                    "WIFI_{}, offsetof(wifi_config_t, sta.{field})",
                    field.to_uppercase()
                ),
            );
        }
        self.constants("WIFI_MODE_STA WIFI_STORAGE_RAM WIFI_IF_STA WIFI_EVENT_STA_DISCONNECTED");
        // Rust binds both SDK pointers at runtime. The relocation audit must see
        // only the remaining g_wifi_osi_funcs reference in the default initializer.
        self.0
            .push_str("#define g_wifi_default_wpa_crypto_funcs {0}\n");
        self.emit(
            "INIT_SECTION",
            "wifi, wifi_init_config_t, WIFI_INIT_CONFIG_DEFAULT",
        );
        self.0.push_str("#undef g_wifi_default_wpa_crypto_funcs\n");
    }
}

fn main() -> io::Result<()> {
    let path = env::args_os().nth(1).expect("missing SDK probe output");
    let mut probe = Probe::default();
    probe.posix();
    probe.application();
    probe.device();
    probe.network();
    checks::validate(&mut probe);
    fs::write(path, probe.0)
}
