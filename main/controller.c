#include "controller.h"
#include "diagnostics.h"
#include "gameboy/usb_gamepad.h"
#include "input.h"
#include "usb_detect.h"
#include "esp_log.h"
#include <stdarg.h>

static nvs_handle_t settings;
static vprintf_like_t previous_log;
extern void inkboy_controller_usb_report(uint8_t mask);
extern void inkboy_controller_usb_disconnected(void);

static void usb_report(uint8_t mask, void *unused) { (void)unused; inkboy_controller_usb_report(mask); }
static void usb_disconnected(void *unused) { (void)unused; inkboy_controller_usb_disconnected(); }

static int discard_log(const char *format, va_list args)
{
    (void)format; (void)args;
    return 0;
}

static void release_console(void *unused)
{
    (void)unused;
    if (!previous_log) previous_log = esp_log_set_vprintf(discard_log);
}

static void restore_console(void *unused)
{
    (void)unused;
    if (!previous_log) return;
    esp_log_set_vprintf(previous_log);
    previous_log = NULL;
}


esp_err_t inkboy_controller_usb_start(void)
{
    const usb_gamepad_config_t config = {
        .report = usb_report, .disconnected = usb_disconnected,
        .release_console = release_console, .restore_console = restore_console,
    };
    return usb_gamepad_start(&config);
}

uint8_t inkboy_controller_load(nvs_handle_t nvs)
{
    settings = nvs;
    uint8_t stored;
    return nvs_get_u8(settings, "controller", &stored) == ESP_OK ? stored : 0;
}

esp_err_t inkboy_controller_save(uint8_t transport)
{
    esp_err_t error = nvs_set_u8(settings, "controller", transport);
    if (!error) error = nvs_commit(settings);
    return error;
}

void inkboy_controller_log(unsigned transport, esp_err_t error, bool warning)
{
    if (warning) ESP_LOGW("player", "PLAYER_CONTROLLER,transport,%s,result,%s", controller_transport_name(transport), esp_err_to_name(error));
    else ESP_LOGI("player", "PLAYER_CONTROLLER,transport,%s,result,%s", controller_transport_name(transport), esp_err_to_name(error));
}

void inkboy_controller_log_access(bool serial, esp_err_t error)
{
    ESP_LOGI("player", "PLAYER_USB_ACCESS,serial,%u,result,%s", serial, esp_err_to_name(error));
}

void inkboy_controller_log_park(esp_err_t error, bool after_probe, bool ignore)
{
    ESP_LOGI("player", "PLAYER_USB_DETECT,park,%s,after_probe,%u,ignore,%u", esp_err_to_name(error), after_probe, ignore);
}

int inkboy_controller_diagnostic(void)
{
#ifdef INKBOY_DIAGNOSTICS
    return diagnostics_controller();
#else
    return -1;
#endif
}

static void plugged_isr(void *unused) { (void)unused; input_notify_from_isr(); }
void inkboy_controller_watch(bool on) { usb_detect_watch(on, on ? plugged_isr : NULL, NULL); }
