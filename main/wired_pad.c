#include "wired_pad.h"
#include "driver/gpio.h"
#include "driver/i2c_master.h"
#include "esp_log.h"

/* ESP-IDF configuration structs and bus/device lifetime stay at the SDK boundary. */
static i2c_master_bus_handle_t bus;
static i2c_master_dev_handle_t device;

esp_err_t inkboy_wired_bus_start(void)
{
    const gpio_config_t interrupt = {.pin_bit_mask = 1ULL << WIRED_PAD_INT, .mode = GPIO_MODE_INPUT,
                                     .pull_up_en = GPIO_PULLUP_ENABLE};
    const i2c_master_bus_config_t config = {.i2c_port = I2C_NUM_1, .sda_io_num = WIRED_PAD_SDA,
        .scl_io_num = WIRED_PAD_SCL, .clk_source = I2C_CLK_SRC_DEFAULT, .glitch_ignore_cnt = 7,
        .flags.enable_internal_pullup = true};
    esp_err_t error = gpio_config(&interrupt);
    if (!error) error = gpio_sleep_sel_dis(WIRED_PAD_SDA);
    if (!error) error = gpio_sleep_sel_dis(WIRED_PAD_SCL);
    if (!error && !bus) error = i2c_new_master_bus(&config, &bus);
    return error;
}
esp_err_t inkboy_wired_attach(uint8_t address)
{
    const i2c_device_config_t config = {.dev_addr_length = I2C_ADDR_BIT_LEN_7,
                                        .device_address = address, .scl_speed_hz = 400000};
    return i2c_master_bus_add_device(bus, &config, &device);
}
void inkboy_wired_detach(void)
{
    if (device) (void)i2c_master_bus_rm_device(device);
    device = NULL;
}
esp_err_t inkboy_wired_write(const uint8_t *data, size_t length)
{
    return i2c_master_transmit(device, data, length, 20);
}
esp_err_t inkboy_wired_read(uint8_t reg, uint8_t *data, size_t length)
{
    return i2c_master_transmit_receive(device, &reg, 1, data, length, 20);
}
void inkboy_wired_log(esp_err_t error, uint8_t address)
{
    if (error) ESP_LOGW("player", "PLAYER_WIRED,start,%s", esp_err_to_name(error));
    else ESP_LOGI("player", "PLAYER_WIRED,address,0x%02x", address);
}
