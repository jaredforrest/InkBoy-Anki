/* Plays a built-in ROM on the GDEM0189T61 without a controller or card. Serial: d dithered, g
 * grayscale, s standard. t moving patches, u and v the same with the 1.54-inch and the Default
 * doses, held at the end. c and m run grids. w compares 5 to 12 pulses to white, W shows a
 * full-refresh white to compare with. f <holds> <K>D> <K>L> <K>W> <D>K> <D>L> <D>W> <L>K> <L>D>
 * <L>W> <W>K> <W>D> <W>L> <DKD> <LWL> <DWD> <LKL> <LDL> stops moving patches mid-flight. Before
 * those: b shade bars instead of the game, l two minutes instead of 20 s, 1-5 darkness. */
#include "fast_display.h"
#include "display_preset.h"
#include "gray_motion.h"
#include "gb_emulator.h"
#include "gb_video.h"
#include "latest_frame.h"
#include "screen.h"
#include "screen_draw.h"
#include "ws154_pins.h"
#include "ws154_power.h"
#include "driver/gpio.h"
#include "driver/usb_serial_jtag.h"
#include "esp_log.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern const uint8_t rom_start[] asm("_binary_probe_rom_start");
extern const uint8_t rom_end[] asm("_binary_probe_rom_end");

static bool show_bars;
static int64_t run_us = 20000000;
static latest_frame_t latest;

static void say(const char *text) {
    usb_serial_jtag_write_bytes(text, strlen(text), pdMS_TO_TICKS(1000));
}

static void emulate(void *unused) {
    (void)unused;
    const int64_t epoch = esp_timer_get_time();
    for (uint32_t n = 1;; ++n) {
        if (!gb_emulator_frame(false)) {
            say("\r\nEMULATOR FAILED\r\n");
            vTaskDelete(NULL);
        }
        latest_frame_publish(&latest, gb_emulator_pixels());
        const int64_t wait = epoch + (int64_t)gb_frame_time_us(n) - esp_timer_get_time();
        vTaskDelay(wait > 1000 ? pdMS_TO_TICKS(wait / 1000) : 1);
    }
}

/* White to black, left to right. Each row of bars reaches its shade from a different one. */
static void draw_bars(uint8_t *packed, unsigned step) {
    const unsigned left = step < 12 ? 12 - step : 0;
    for (unsigned y = 0; y < 144; ++y)
        for (unsigned x = 0; x < 160; ++x) {
            const unsigned shade = (x / 40 + left * (y / 48 + 1)) & 3, shift = 2 * (x & 3);
            uint8_t *byte = packed + (y * 160 + x) / 4;
            *byte = (uint8_t)((*byte & ~(3u << shift)) | shade << shift);
        }
}

static unsigned patch_x(int64_t elapsed_us, char motion);

static unsigned convert(display_mode_t mode, uint8_t *panel, unsigned step, char motion) {
    uint8_t *packed = screen_packed_image();
    if (motion)
        gray_motion_render(packed, patch_x((int64_t)step * 1000, motion));
    else if (show_bars)
        draw_bars(packed, step);
    else
        memcpy(packed, latest_frame_acquire(&latest), GB_PACKED_BYTES);
    if (mode != DISPLAY_GRAYSCALE) {
        fast_display_set_gray_game(NULL);
        return gb_video_convert_fast(screen_video(), packed, panel);
    }
    fast_display_set_gray_game(packed);
    return gb_video_prepare_gray(screen_video(), packed, panel);
}

static int freeze_args[18];
enum { FREEZE_SPEED = 60, FREEZE_X = 110 };

static void read_freeze_args(void) {
    char text[80] = "";
    for (unsigned length = 0; length + 1 < sizeof text;) {
        if (!usb_serial_jtag_read_bytes(text + length, 1, pdMS_TO_TICKS(2000)) ||
            text[length] == '\n') {
            text[length] = 0;
            break;
        }
        text[++length] = 0;
    }
    char *at = text;
    for (unsigned i = 0; i < 18; ++i)
        freeze_args[i] = strtol(at, &at, 10);
}

static unsigned patch_x(int64_t elapsed_us, char motion) {
    if (motion != 'f')
        return gray_motion_x(elapsed_us);
    if (elapsed_us < 1000000)
        return 0;
    const unsigned x = (unsigned)((elapsed_us - 1000000) * FREEZE_SPEED / 1000000);
    return x < FREEZE_X ? x : FREEZE_X;
}

#include "gdem_play_impl.h"

#include "gdem_probe_calibration.h"

static void run_mode(uint8_t command, bool *started) {
    bool motion = command == 't' || command == 'u' || command == 'v' || command == 'f';
    if (command == 'f')
        read_freeze_args();
    if (!motion && !*started)
        *started = xTaskCreatePinnedToCore(emulate, "gb_player", 8192, NULL, 4, NULL, 1) == pdPASS;
    play(command == 'g' || motion ? DISPLAY_GRAYSCALE
         : command == 's'         ? DISPLAY_STANDARD
                                  : DISPLAY_DITHERED,
         motion ? command : 0);
}
static void probe_command(uint8_t command, bool *started) {
    if (command == 'b')
        show_bars = true;
    if (command == 'l')
        run_us = 120000000;
    static const uint8_t vcom[] = {0x18, 0x20, 0x2a, 0x36, 0x44};
    if (command >= '1' && command <= '5') {
        if (ssd1681_gdem0189t61_vcom(vcom[command - '1']))
            calibration_vcom = command - '0';
    }
    if (command == 'c' || command == 'm') {
        calibration_command(command == 'm');
        return;
    }
    if (command == 'w' || command == 'W') {
        calibration_whites(command == 'W');
        return;
    }
    if (!strchr("dgstuvf", command))
        return;
    run_mode(command, started);
}
void app_main(void) {
    if (ws154_power_latch_on(WS154_BATTERY_LATCH))
        return;
    gpio_deep_sleep_hold_dis();
    gpio_hold_dis(WS154_EPD_PWR);
    usb_serial_jtag_driver_config_t usb = USB_SERIAL_JTAG_DRIVER_CONFIG_DEFAULT();
    if (usb_serial_jtag_driver_install(&usb))
        return;
    esp_log_level_set("*", ESP_LOG_WARN);
    if (!gb_emulator_init(rom_start, (size_t)(rom_end - rom_start))) {
        say("\r\nROM REJECTED\r\n");
        return;
    }
    latest_frame_seed(&latest, gb_emulator_pixels());
    bool started = false;
    for (;;) {
        uint8_t command = 0;
        say("\r\nPROBE READY\r\n");
        while (!usb_serial_jtag_read_bytes(&command, 1, pdMS_TO_TICKS(1000))) {
        }
        probe_command(command, &started);
    }
}
