//! Compile-only first-light inspection. The target compiler records each
//! SDK value as a symbol size plus one, without linking any probe code.
use std::{env, fmt::Write, fs, io};

fn value(out: &mut String, key: &str, expression: &str) {
    writeln!(
        out,
        "const unsigned char inkboy_abi_{key}[({expression}) + 1] = {{0}};"
    )
    .unwrap();
}

fn layout(out: &mut String, prefix: &str, ty: &str, fields: &[(&str, &str)]) {
    writeln!(
        out,
        "_Static_assert(_Alignof({ty}) <= 8, \"SPI alignment\");"
    )
    .unwrap();
    value(out, &format!("{prefix}_SIZE"), &format!("sizeof({ty})"));
    for (key, member) in fields {
        writeln!(
            out,
            "_Static_assert(sizeof((({ty} *)0)->{member}) == 4, \"SPI field width\");"
        )
        .unwrap();
        value(
            out,
            &format!("{prefix}_{key}"),
            &format!("offsetof({ty}, {member})"),
        );
    }
}

fn main() -> io::Result<()> {
    let mut out = String::new();
    for header in [
        "stdbool",
        "stdint",
        "stddef",
        "esp_err",
        "driver/gpio",
        "driver/spi_master",
        "ws154_pins",
        "esp_system",
        "freertos/FreeRTOS",
    ] {
        writeln!(out, "#include \"{header}.h\"").unwrap();
    }
    for name in "WS154_BATTERY_LATCH WS154_BTN_BOOT WS154_EPD_PWR WS154_EPD_BUSY
        WS154_EPD_RST WS154_EPD_DC WS154_EPD_CS WS154_EPD_CLK WS154_EPD_MOSI
        ESP_RST_PANIC ESP_RST_INT_WDT ESP_RST_TASK_WDT ESP_RST_WDT ESP_RST_BROWNOUT
        GPIO_MODE_INPUT GPIO_MODE_OUTPUT CONFIG_FREERTOS_HZ SPI2_HOST SPI_DMA_CH_AUTO
        ESP_ERR_TIMEOUT ESP_ERR_INVALID_STATE"
        .split_ascii_whitespace()
    {
        value(&mut out, name, name);
    }
    value(&mut out, "GDEM_FRAME_BYTES", "200 * 152 / 8");
    layout(
        &mut out,
        "BUS",
        "spi_bus_config_t",
        &[
            ("MOSI", "mosi_io_num"),
            ("MISO", "miso_io_num"),
            ("CLK", "sclk_io_num"),
            ("WP", "quadwp_io_num"),
            ("HD", "quadhd_io_num"),
            ("MAX", "max_transfer_sz"),
        ],
    );
    layout(
        &mut out,
        "DEVICE",
        "spi_device_interface_config_t",
        &[
            ("HZ", "clock_speed_hz"),
            ("CS", "spics_io_num"),
            ("QUEUE", "queue_size"),
        ],
    );
    layout(
        &mut out,
        "TX",
        "spi_transaction_t",
        &[("LENGTH", "length"), ("DATA", "tx_buffer")],
    );
    fs::write(env::args_os().nth(1).expect("inspection output path"), out)
}
