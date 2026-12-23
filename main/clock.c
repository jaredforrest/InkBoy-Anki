#include "clock.h"
#include "ws154_pins.h"
#include "driver/gpio.h"
#include "driver/i2c_master.h"
#include "esp_log.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include <sys/time.h>
#include <time.h>

static i2c_master_bus_handle_t bus;
static i2c_master_dev_handle_t rtc;
static bool owns_bus;

esp_err_t inkboy_clock_open(bool reuse)
{
    bus = NULL; rtc = NULL; owns_bus = false;
    esp_err_t error = reuse ? i2c_master_get_bus_handle(I2C_NUM_0, &bus) : ESP_FAIL;
    if (error != ESP_OK) {
        const i2c_master_bus_config_t config = {.i2c_port = I2C_NUM_0,
            .sda_io_num = WS154_I2C_SDA, .scl_io_num = WS154_I2C_SCL,
            .clk_source = I2C_CLK_SRC_DEFAULT, .glitch_ignore_cnt = 7,
            .flags.enable_internal_pullup = true};
        error = i2c_new_master_bus(&config, &bus);
        owns_bus = error == ESP_OK;
    }
    const i2c_device_config_t device = {.dev_addr_length = I2C_ADDR_BIT_LEN_7,
        .device_address = 0x51, .scl_speed_hz = 100000};
    if (!error) error = i2c_master_bus_add_device(bus, &device, &rtc);
    return error;
}

void inkboy_clock_close(void)
{
    if (rtc) i2c_master_bus_rm_device(rtc);
    if (owns_bus) i2c_del_master_bus(bus);
    rtc = NULL; bus = NULL; owns_bus = false;
}

esp_err_t inkboy_clock_read(uint8_t *control, uint8_t time[7])
{
    uint8_t reg = 0;
    esp_err_t error = i2c_master_transmit_receive(rtc, &reg, 1, control, 1, 100);
    reg = 0x04;
    if (!error) error = i2c_master_transmit_receive(rtc, &reg, 1, time, 7, 100);
    return error;
}

esp_err_t inkboy_clock_write(const uint8_t *data, size_t size)
{
    return i2c_master_transmit(rtc, data, size, 100);
}

static void audio_rail(bool on)
{
    const gpio_config_t outputs = {.pin_bit_mask = (1ULL << WS154_CODEC_RAIL) | (1ULL << WS154_AMP_ENABLE),
                                   .mode = GPIO_MODE_OUTPUT};
    gpio_set_level(WS154_AMP_ENABLE, 0);
    gpio_set_level(WS154_CODEC_RAIL, on ? 0 : 1);
    gpio_config(&outputs);
    gpio_hold_dis(WS154_AMP_ENABLE);
    gpio_hold_dis(WS154_CODEC_RAIL);
    gpio_set_level(WS154_CODEC_RAIL, on ? 0 : 1);
}


void inkboy_clock_rail_retry(void) { audio_rail(true); vTaskDelay(pdMS_TO_TICKS(30)); }
void inkboy_clock_rail_off(void) { audio_rail(false); }
int64_t inkboy_clock_system_now(void) { return (int64_t)time(NULL); }
void inkboy_clock_system_set(int64_t seconds)
{
    const struct timeval now = {.tv_sec = (time_t)seconds};
    settimeofday(&now, NULL);
}
void inkboy_clock_log_absent(esp_err_t error, bool valid)
{
    ESP_LOGW("clock", "CLOCK_RTC_ABSENT,error,%s,system_time_kept,%u", esp_err_to_name(error), valid);
}
void inkboy_clock_log_read(int64_t when, bool rail)
{
    ESP_LOGI("clock", "CLOCK_RTC,unix,%lld,rail,%u", (long long)when, rail);
}
void inkboy_clock_log_reset(uint8_t control, uint8_t seconds, int64_t when, esp_err_t error)
{
    ESP_LOGW("clock", "CLOCK_RTC_RESET,control,0x%02x,seconds,0x%02x,unix,%lld,write,%s",
             control, seconds, (long long)when, esp_err_to_name(error));
}
