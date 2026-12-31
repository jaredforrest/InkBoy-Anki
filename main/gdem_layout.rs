//! Compile-only first-light inspection. The target compiler records each
//! SDK value as a symbol size plus one, without linking any probe code.
use std::{
    env, fs,
    io::{self, Write},
};

fn value(out: &mut Vec<u8>, key: &str, expression: &str) -> io::Result<()> {
    writeln!(
        out,
        "const unsigned char inkboy_abi_{key}[({expression}) + 1] = {{0}};"
    )
}

fn layout(out: &mut Vec<u8>, prefix: &str, ty: &str, fields: &[(&str, &str)]) -> io::Result<()> {
    writeln!(
        out,
        "_Static_assert(_Alignof({ty}) <= 8, \"SPI alignment\");"
    )?;
    value(out, &format!("{prefix}_SIZE"), &format!("sizeof({ty})"))?;
    for (key, member) in fields {
        writeln!(
            out,
            "_Static_assert(sizeof((({ty} *)0)->{member}) == 4, \"SPI field width\");"
        )?;
        value(
            out,
            &format!("{prefix}_{key}"),
            &format!("offsetof({ty}, {member})"),
        )?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let output = env::args_os().nth(1).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "missing inspection output path",
        )
    })?;
    fs::write(output, probe()?)
}

fn probe() -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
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
        writeln!(out, "#include \"{header}.h\"")?;
    }
    for name in "WS154_BATTERY_LATCH WS154_BTN_BOOT WS154_EPD_PWR WS154_EPD_BUSY
        WS154_EPD_RST WS154_EPD_DC WS154_EPD_CS WS154_EPD_CLK WS154_EPD_MOSI
        ESP_RST_PANIC ESP_RST_INT_WDT ESP_RST_TASK_WDT ESP_RST_WDT ESP_RST_BROWNOUT
        GPIO_MODE_INPUT GPIO_MODE_OUTPUT CONFIG_FREERTOS_HZ SPI2_HOST SPI_DMA_CH_AUTO
        ESP_ERR_TIMEOUT ESP_ERR_INVALID_STATE"
        .split_ascii_whitespace()
    {
        value(&mut out, name, name)?;
    }
    value(&mut out, "GDEM_FRAME_BYTES", "200 * 152 / 8")?;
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
    )?;
    layout(
        &mut out,
        "DEVICE",
        "spi_device_interface_config_t",
        &[
            ("HZ", "clock_speed_hz"),
            ("CS", "spics_io_num"),
            ("QUEUE", "queue_size"),
        ],
    )?;
    layout(
        &mut out,
        "TX",
        "spi_transaction_t",
        &[("LENGTH", "length"), ("DATA", "tx_buffer")],
    )?;
    Ok(out)
}
