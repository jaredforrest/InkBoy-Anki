/* Shared GDEM0189T61 transport. Only the vendor OTP waveforms are used. */
#include "gdem_panel.h"
#include <stdbool.h>
#include <stdint.h>
#include "driver/gpio.h"
#include "driver/spi_master.h"
#include "esp_log.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "ws154_pins.h"

static const char *TAG = "gdem0189t61";
static spi_device_handle_t spi;
static bool bus_open, panel_on, refreshed;

static esp_err_t idle(unsigned timeout_ms)
{
    int64_t end = esp_timer_get_time() + timeout_ms * 1000LL;
    while (gpio_get_level(WS154_EPD_BUSY)) {
        if (esp_timer_get_time() >= end) {
            ESP_LOGE(TAG, "BUSY timeout");
            return ESP_ERR_TIMEOUT;
        }
        vTaskDelay(pdMS_TO_TICKS(10));
    }
    return ESP_OK;
}

static esp_err_t tx(bool data, const void *buf, size_t len)
{
    esp_err_t err = gpio_set_level(WS154_EPD_DC, data);
    if (err) return err;
    spi_transaction_t t = {.length = len * 8, .tx_buffer = buf};
    return spi_device_polling_transmit(spi, &t);
}

static esp_err_t reg_write(uint8_t cmd, const uint8_t *data, size_t len)
{
    esp_err_t err = idle(10000);
    if (!err) err = tx(false, &cmd, 1);
    if (!err && len) err = tx(true, data, len);
    return err;
}

static esp_err_t reset_panel(bool full)
{
    esp_err_t err = gpio_set_level(WS154_EPD_RST, 0);
    if (err) return err;
    vTaskDelay(pdMS_TO_TICKS(full ? 20 : 10));
    err = gpio_set_level(WS154_EPD_RST, 1);
    if (err) return err;
    vTaskDelay(pdMS_TO_TICKS(full ? 50 : 10));
    if (!full) return ESP_OK;
    err = reg_write(0x12, NULL, 0);
    if (err) return err;
    vTaskDelay(pdMS_TO_TICKS(10));
    return ESP_OK;
}

esp_err_t gdem_panel_open(void)
{
    /* Set the inactive latch before enabling the supply GPIO output. */
    esp_err_t err = gpio_set_level(WS154_EPD_PWR, 1);
    if (!err) err = gpio_set_direction(WS154_EPD_PWR, GPIO_MODE_OUTPUT);
    if (!err) err = gpio_set_level(WS154_EPD_PWR, 0);
    if (err) return err;
    panel_on = true;
    vTaskDelay(pdMS_TO_TICKS(10));
    err = gpio_set_direction(WS154_EPD_RST, GPIO_MODE_OUTPUT);
    if (!err) err = gpio_set_direction(WS154_EPD_DC, GPIO_MODE_OUTPUT);
    if (!err) err = gpio_set_direction(WS154_EPD_BUSY, GPIO_MODE_INPUT);
    if (err) return err;
    spi_bus_config_t bus = {
        .mosi_io_num = WS154_EPD_MOSI,
        .miso_io_num = -1,
        .sclk_io_num = WS154_EPD_CLK,
        .quadwp_io_num = -1,
        .quadhd_io_num = -1,
        .max_transfer_sz = GDEM_FRAME_BYTES,
    };
    err = spi_bus_initialize(SPI2_HOST, &bus, SPI_DMA_CH_AUTO);
    if (err) return err;
    bus_open = true;
    spi_device_interface_config_t dev = {
        .clock_speed_hz = 10000000,
        .mode = 0,
        .spics_io_num = WS154_EPD_CS,
        .queue_size = 1,
    };
    err = spi_bus_add_device(SPI2_HOST, &dev, &spi);
    if (err) return err;
    err = gpio_set_level(WS154_EPD_RST, 1);
    if (err) return err;
    vTaskDelay(pdMS_TO_TICKS(50));
    err = reset_panel(true);
    return err ? err : idle(10000);
}

static esp_err_t activate(void)
{
    esp_err_t err = reg_write(0x20, NULL, 0);
    if (err) return err;
    /* BUSY can assert shortly after activation. Require an observed pulse. */
    int64_t deadline = esp_timer_get_time() + 1000000;
    while (!gpio_get_level(WS154_EPD_BUSY)) {
        if (esp_timer_get_time() >= deadline) {
            ESP_LOGE(TAG, "No BUSY assertion after activation");
            return ESP_ERR_TIMEOUT;
        }
        vTaskDelay(1);
    }
    err = idle(30000);
    if (!err) refreshed = true;
    return err;
}

static esp_err_t reg_byte(uint8_t cmd, uint8_t value)
{
    return reg_write(cmd, &value, sizeof value);
}

static esp_err_t write_frame(uint8_t cmd, const uint8_t *frame)
{
    const uint8_t ycur[] = {151, 0};
    esp_err_t err = reg_byte(0x4e, 0);
    if (!err) err = reg_write(0x4f, ycur, sizeof ycur);
    if (!err) err = reg_write(cmd, frame, GDEM_FRAME_BYTES);
    return err;
}

static esp_err_t configure_window(bool full)
{
    const uint8_t gates[] = {0x97, 0, 0};
    const uint8_t xwin[] = {0, 24};
    /* Match the vendor sample's descending Y addressing. Pattern rows are
     * generated in wire order, starting at RAM Y=151. */
    const uint8_t ywin[] = {151, 0, 0, 0};
    esp_err_t err = (!full || refreshed) ? reset_panel(full) : ESP_OK;
    if (err) return err;
    if (full) {
        err = reg_write(0x01, gates, sizeof gates);
        if (!err) err = reg_byte(0x11, 0x01);
    } else {
        err = reg_byte(0x3c, 0x80);
    }
    if (!err) err = reg_write(0x44, xwin, sizeof xwin);
    if (!err) err = reg_write(0x45, ywin, sizeof ywin);
    if (!err && full) err = reg_byte(0x3c, 0x05);
    if (!err && full) err = reg_byte(0x18, 0x80);
    return err;
}

esp_err_t gdem_panel_refresh(const uint8_t *frame, bool full, bool seed_previous)
{
    esp_err_t err = configure_window(full);
    if (!err) err = write_frame(0x24, frame);
    if (!err && full && seed_previous) err = write_frame(0x26, frame);
    if (!err) err = reg_byte(0x22, full ? 0xf7 : 0xff);
    return err ? err : activate();
}

static void record_error(esp_err_t *result, esp_err_t error, const char *operation)
{
    if (error != ESP_OK) {
        ESP_LOGE(TAG, "%s failed: %s", operation, esp_err_to_name(error));
        if (*result == ESP_OK) *result = error;
    }
}

esp_err_t gdem_panel_close(bool success)
{
    esp_err_t result = ESP_OK;
    if (success && spi) {
        record_error(&result, reg_byte(0x10, 1), "Panel sleep");
        vTaskDelay(pdMS_TO_TICKS(100));
    }
    if (spi) {
        record_error(&result, spi_bus_remove_device(spi), "SPI device removal");
        spi = NULL;
    }
    if (bus_open) {
        record_error(&result, spi_bus_free(SPI2_HOST), "SPI bus release");
        bus_open = false;
    }
    if (panel_on) {
        const gpio_num_t signals[] = {WS154_EPD_RST, WS154_EPD_DC, WS154_EPD_CS,
                                      WS154_EPD_CLK, WS154_EPD_MOSI};
        for (size_t i = 0; i < sizeof signals / sizeof signals[0]; ++i) {
            record_error(&result, gpio_set_direction(signals[i], GPIO_MODE_INPUT),
                         "Signal isolation");
        }
    }
    /* Always attempt the supply cutoff, including after a failed startup. */
    esp_err_t cutoff = gpio_set_level(WS154_EPD_PWR, 1);
    record_error(&result, cutoff, "Panel power cutoff");
    if (cutoff == ESP_OK) panel_on = false;
    refreshed = false;
    return result;
}
