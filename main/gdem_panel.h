#pragma once
#include <stdbool.h>
#include <stdint.h>
#include "esp_err.h"
#define GDEM_WIDTH 200
#define GDEM_HEIGHT 152
#define GDEM_FRAME_BYTES (GDEM_WIDTH * GDEM_HEIGHT / 8)
esp_err_t gdem_panel_open(void);
esp_err_t gdem_panel_refresh(const uint8_t *wire_frame, bool full, bool seed_previous);
esp_err_t gdem_panel_close(bool success);

#ifdef INKBOY_FIRST_LIGHT_ABI
/* Compile-time SDK layout probes only. No target object is linked. */
#include <stddef.h>
#include "driver/gpio.h"
#include "driver/spi_master.h"
#include "ws154_pins.h"
#include "esp_system.h"
#include "freertos/FreeRTOS.h"
#define CONSTANT(name) const unsigned char inkboy_abi_##name[(name) + 1] = {0}
#define SDK_SIZE(name,type) const unsigned char inkboy_abi_##name[sizeof(type) + 1] = {0}; \
    _Static_assert(_Alignof(type) <= 8, "SPI alignment")
#define SDK_FIELD(name,type,field) const unsigned char inkboy_abi_##name[offsetof(type,field) + 1] = {0}; \
    _Static_assert(sizeof(((type *)0)->field) == 4, "SPI field width")
CONSTANT(WS154_BATTERY_LATCH);
CONSTANT(WS154_BTN_BOOT);
CONSTANT(WS154_EPD_PWR);
CONSTANT(WS154_EPD_BUSY);
CONSTANT(WS154_EPD_RST);
CONSTANT(WS154_EPD_DC);
CONSTANT(WS154_EPD_CS);
CONSTANT(WS154_EPD_CLK);
CONSTANT(WS154_EPD_MOSI);
CONSTANT(ESP_RST_PANIC);
CONSTANT(ESP_RST_INT_WDT);
CONSTANT(ESP_RST_TASK_WDT);
CONSTANT(ESP_RST_WDT);
CONSTANT(ESP_RST_BROWNOUT);
CONSTANT(GPIO_MODE_INPUT);
CONSTANT(GPIO_MODE_OUTPUT);
CONSTANT(CONFIG_FREERTOS_HZ);
CONSTANT(SPI2_HOST);
CONSTANT(SPI_DMA_CH_AUTO);
CONSTANT(ESP_ERR_TIMEOUT);
CONSTANT(ESP_ERR_INVALID_STATE);
CONSTANT(GDEM_FRAME_BYTES);
SDK_SIZE(BUS_SIZE, spi_bus_config_t);
SDK_FIELD(BUS_MOSI, spi_bus_config_t, mosi_io_num);
SDK_FIELD(BUS_MISO, spi_bus_config_t, miso_io_num);
SDK_FIELD(BUS_CLK, spi_bus_config_t, sclk_io_num);
SDK_FIELD(BUS_WP, spi_bus_config_t, quadwp_io_num);
SDK_FIELD(BUS_HD, spi_bus_config_t, quadhd_io_num);
SDK_FIELD(BUS_MAX, spi_bus_config_t, max_transfer_sz);
SDK_SIZE(DEVICE_SIZE, spi_device_interface_config_t);
SDK_FIELD(DEVICE_HZ, spi_device_interface_config_t, clock_speed_hz);
SDK_FIELD(DEVICE_CS, spi_device_interface_config_t, spics_io_num);
SDK_FIELD(DEVICE_QUEUE, spi_device_interface_config_t, queue_size);
SDK_SIZE(TX_SIZE, spi_transaction_t);
SDK_FIELD(TX_LENGTH, spi_transaction_t, length);
SDK_FIELD(TX_DATA, spi_transaction_t, tx_buffer);
#endif
