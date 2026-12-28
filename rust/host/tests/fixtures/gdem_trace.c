// Host-only first-light transport audit. No ESP hardware or timing assumptions.
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include "gdem_panel.h"
#include "driver/gpio.h"
#include "driver/spi_master.h"
#include "esp_timer.h"
#include "freertos/task.h"
#include "ws154_pins.h"

static uint8_t frame[GDEM_FRAME_BYTES], command;
static unsigned calls, fail_at, cutoff, dc, pulses, mode;
static int64_t clock_us;
static bool trace;
static int event(char kind, int a, int b) {
    if (trace)
        printf("%c %d %d\n", kind, a, b);
    return ++calls == fail_at ? ESP_FAIL : ESP_OK;
}
void host_log(char level, const char *tag, const char *format, ...) {
    (void)tag;
    if (trace)
        printf("%c %s\n", level, format);
}
const char *esp_err_to_name(esp_err_t err) {
    (void)err;
    return "test";
}
int64_t esp_timer_get_time(void) { return clock_us; }
void vTaskDelay(TickType_t ticks) {
    if (trace)
        printf("delay %u\n", ticks);
    clock_us += 1000LL * ticks;
}
esp_err_t gpio_set_level(gpio_num_t pin, uint32_t level) {
    if (pin == WS154_EPD_DC)
        dc = level;
    if (pin == WS154_EPD_PWR && level)
        cutoff++;
    return event('G', pin, level);
}
esp_err_t gpio_set_direction(gpio_num_t pin, int direction) { return event('D', pin, direction); }
int gpio_get_level(gpio_num_t pin) {
    assert(pin == WS154_EPD_BUSY);
    if (mode == 1 || (mode == 3 && pulses))
        return 1;
    if (mode == 2 || !pulses)
        return 0;
    --pulses;
    return 1;
}
esp_err_t spi_bus_initialize(int host, const spi_bus_config_t *cfg, int dma) {
    assert(cfg->mosi_io_num == WS154_EPD_MOSI && cfg->sclk_io_num == WS154_EPD_CLK);
    assert(cfg->miso_io_num == -1 && cfg->max_transfer_sz == GDEM_FRAME_BYTES);
    return event('I', host, dma);
}
esp_err_t spi_bus_free(int host) { return event('F', host, 0); }
esp_err_t spi_bus_add_device(int host, const spi_device_interface_config_t *cfg,
                             spi_device_handle_t *dev) {
    assert(cfg->mode == 0 && cfg->clock_speed_hz == 10000000 && cfg->queue_size == 1);
    int result = event('A', host, cfg->spics_io_num);
    if (!result)
        *dev = (spi_device_handle_t)frame;
    return result;
}
esp_err_t spi_bus_remove_device(spi_device_handle_t dev) {
    assert(dev == (spi_device_handle_t)frame);
    return event('R', 0, 0);
}
static void check_payload(const uint8_t *data, size_t size) {
    switch (command) {
    case 0x18:
        assert(size == 1 && data[0] == 0x80);
        break;
    case 0x4e:
        assert(size == 1 && !data[0]);
        break;
    case 0x4f:
        assert(size == 2 && !memcmp(data, "\x97\0", 2));
        break;
    case 0x24:
    case 0x26:
        assert(size == sizeof frame && !memcmp(data, frame, size));
        break;
    case 0x22:
        assert(size == 1 && (data[0] == 0xff || data[0] == 0xf7));
        break;
    default:
        assert(0);
    }
}
static void check_data(const uint8_t *data, size_t size) {
    switch (command) {
    case 0x01:
        assert(size == 3 && !memcmp(data, "\x97\0\0", 3));
        break;
    case 0x11:
    case 0x10:
        assert(size == 1 && data[0] == 1);
        break;
    case 0x44:
        assert(size == 2 && !memcmp(data, "\0\x18", 2));
        break;
    case 0x45:
        assert(size == 4 && !memcmp(data, "\x97\0\0\0", 4));
        break;
    case 0x3c:
        assert(size == 1 && (data[0] == 5 || data[0] == 0x80));
        break;
    default:
        check_payload(data, size);
    }
}
esp_err_t spi_device_polling_transmit(spi_device_handle_t dev, spi_transaction_t *t) {
    assert(dev == (spi_device_handle_t)frame && t->length % 8 == 0);
    const uint8_t *bytes = t->tx_buffer;
    size_t size = t->length / 8;
    if (dc)
        check_data(bytes, size);
    else {
        assert(size == 1);
        command = bytes[0];
        assert(memchr("\x12\x01\x11\x44\x45\x3c\x18\x4e\x4f\x24\x26\x22\x20\x10", command, 14));
        if (command == 0x20)
            pulses = 2;
    }
    if (trace)
        fwrite(bytes, 1, size, stdout);
    return event('T', dc, (int)size);
}
static void scenario(unsigned fault, unsigned busy) {
    mode = busy;
    calls = cutoff = pulses = clock_us = 0;
    fail_at = fault;
    int status = gdem_panel_open();
    if (!status)
        status = gdem_panel_refresh(frame, true, true);
    if (!status)
        status = gdem_panel_refresh(frame, false, true);
    if (!status)
        status = gdem_panel_refresh(frame, true, false);
    int result = gdem_panel_close(status == ESP_OK);
    assert(cutoff == 2);
    if (trace)
        printf("end %u %u %d %d\n", fault, busy, status, result);
    if (busy)
        assert(status == ESP_ERR_TIMEOUT);
    else if (fault)
        assert(status != ESP_OK || result != ESP_OK);
    else
        assert(!status && !result);
}
int main(int argc, char **argv) {
    (void)argv;
    trace = argc > 1;
    for (unsigned i = 0; i < sizeof frame; ++i)
        frame[i] = (uint8_t)(i * 37);
    scenario(0, 0);
    unsigned operations = calls;
    for (unsigned i = 1; i <= operations; ++i)
        scenario(i, 0);
    for (unsigned i = 1; i <= 3; ++i)
        scenario(0, i);
    fprintf(stderr,
            "Audited first-light transport with %u injected failures and three BUSY faults.\n",
            operations);
}
