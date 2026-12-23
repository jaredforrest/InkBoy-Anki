#include "input.h"
#include "ws154_pins.h"
#include "diagnostics.h"
#include "controller.h"
#include "gb_emulator.h"
#include "screen.h"
#include "wired_pad.h"
#include "driver/gpio.h"
#include "esp_log.h"
#include "esp_timer.h"
#include "esp_sleep.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "freertos/task.h"
#include <stdatomic.h>
#include <string.h>

static const char *TAG = "player";
/* Indexed by the Game Boy button bit: A,B,Select,Start,Right,Left,Up,Down. */
static uint8_t mapping[8];
static nvs_handle_t settings;
static int read_pin(int pin)
{
#ifdef INKBOY_DIAGNOSTICS
    int simulated = diagnostics_gpio(pin);
    if (simulated >= 0) return simulated;
#endif
    return gpio_get_level(pin);
}

uint8_t input_buttons(void)
{
    uint8_t raw = controller_raw(), result = 0;
    for (unsigned i = 0; i < 8; ++i) if (raw & mapping[i]) result |= 1u << i;
    return result;
}

static _Atomic bool gameplay;
extern void inkboy_input_reset_sampling(void);
extern bool inkboy_input_button_raw(unsigned index);
extern void inkboy_input_handled(void);
extern bool inkboy_input_quiet(void);
extern bool inkboy_input_sampling_needed(void);
static unsigned events[32];
static _Atomic unsigned event_read, event_write;
static SemaphoreHandle_t waiter;

void input_notify(void) { if (waiter) xSemaphoreGive(waiter); }

void input_wait(int64_t deadline)
{
    const int64_t now = esp_timer_get_time();
    if (!waiter || deadline <= now) return;
    const int64_t ms = (deadline - now + 999) / 1000;
    (void)xSemaphoreTake(waiter, deadline == INT64_MAX || ms >= 86400000 ? portMAX_DELAY : pdMS_TO_TICKS(ms));
}

void inkboy_input_enqueue(unsigned event)
{
    unsigned write = atomic_load(&event_write), read = atomic_load(&event_read);
    if (write - read < 32) { events[write % 32] = event;
#ifdef INKBOY_DIAGNOSTICS
        ESP_LOGI("test", "PLAYER_BUTTON,event,%u,game,%u",event,atomic_load(&gameplay));
#endif
         atomic_store(&event_write, write + 1); input_notify(); }
}

unsigned input_hardware_event(void)
{
    unsigned read = atomic_load(&event_read);
    if (read == atomic_load(&event_write)) return INPUT_NONE;
    unsigned event = events[read % 32];
    atomic_store(&event_read, read + 1);
    if (event == INPUT_PC) (void)controller_toggle_usb();
    return event;
}

void input_set_gameplay(bool enabled)
{
    if (enabled) controller_wake();
    atomic_store(&gameplay, enabled);
}
void input_clear_events(void) { while (input_hardware_event()) {} }
void input_discard_menu_events(void)
{
    atomic_store(&event_read, atomic_load(&event_write));
    inkboy_input_handled();
}

bool inkboy_input_button_down(unsigned index) { return read_pin(index ? WS154_BTN_PWR : WS154_BTN_BOOT) == 0; }
bool inkboy_input_wired_int_low(void) { return read_pin(WIRED_PAD_INT) == 0; }
bool inkboy_input_gameplay(void) { return atomic_load(&gameplay); }
void inkboy_input_log_wired_failure(void) { ESP_LOGW(TAG, "PLAYER_WIRED,read,failed"); }

bool input_board_idle(void)
{
    return inkboy_input_quiet() && !atomic_load(&gameplay) &&
           atomic_load(&event_read) == atomic_load(&event_write);
}

static TaskHandle_t watch_task;
static _Atomic bool interrupts;

void input_watch_wake(void) { if (watch_task) xTaskNotifyGive(watch_task); }

static void button_isr(void *unused)
{
    (void)unused;
    /* Level types would retrigger while held; the task re-arms once sampling is done. */
    gpio_intr_disable(WS154_BTN_BOOT); gpio_intr_disable(WS154_BTN_PWR); gpio_intr_disable(WIRED_PAD_INT);
    BaseType_t woken = pdFALSE;
    if (watch_task) vTaskNotifyGiveFromISR(watch_task, &woken);
    if (woken) portYIELD_FROM_ISR();
}

/* Level, not edge: a change between the last sample and arming fires at once instead of being lost. */
static void arm(bool on)
{
    for (unsigned i = 0; i < 2; ++i) {
        const gpio_num_t pin = i ? WS154_BTN_PWR : WS154_BTN_BOOT;
        if (!on) { gpio_intr_disable(pin); continue; }
        gpio_set_intr_type(pin, inkboy_input_button_raw(i) ? GPIO_INTR_HIGH_LEVEL : GPIO_INTR_LOW_LEVEL);
        gpio_intr_enable(pin);
    }
    if (!on || !wired_pad_active()) { gpio_intr_disable(WIRED_PAD_INT); return; }
    gpio_set_intr_type(WIRED_PAD_INT, GPIO_INTR_LOW_LEVEL);
    gpio_intr_enable(WIRED_PAD_INT);
}

esp_err_t input_sleep_wakeup(bool enable)
{
    if (!atomic_load(&interrupts)) return ESP_ERR_INVALID_STATE;
    if (!enable) {
        esp_err_t error = gpio_wakeup_disable(WS154_BTN_BOOT), other = gpio_wakeup_disable(WS154_BTN_PWR);
        if (wired_pad_active() && !other) other = gpio_wakeup_disable(WIRED_PAD_INT);
        (void)esp_sleep_disable_wakeup_source(ESP_SLEEP_WAKEUP_GPIO);
        return error ? error : other;
    }
    esp_err_t error = gpio_wakeup_enable(WS154_BTN_BOOT, GPIO_INTR_LOW_LEVEL);
    if (!error) error = gpio_wakeup_enable(WS154_BTN_PWR, GPIO_INTR_LOW_LEVEL);
    if (!error && wired_pad_active()) error = gpio_wakeup_enable(WIRED_PAD_INT, GPIO_INTR_LOW_LEVEL);
    if (!error) error = esp_sleep_enable_gpio_wakeup();
    if (error) (void)input_sleep_wakeup(false);
    return error;
}
void input_notify_from_isr(void)
{
    BaseType_t woken = pdFALSE;
    if (waiter) xSemaphoreGiveFromISR(waiter, &woken);
    if (woken) portYIELD_FROM_ISR();
}


/* Arming the level BOOT already has must interrupt at once; otherwise keep the old 10 ms polling. */
static bool interrupts_work(void)
{
    gpio_set_intr_type(WS154_BTN_BOOT, gpio_get_level(WS154_BTN_BOOT) ? GPIO_INTR_HIGH_LEVEL : GPIO_INTR_LOW_LEVEL);
    gpio_intr_enable(WS154_BTN_BOOT);
    const bool fired = ulTaskNotifyTake(pdTRUE, pdMS_TO_TICKS(50)) > 0;
    arm(false);
    return fired;
}

static void watch_buttons(void *unused)
{
    (void)unused;
    if (atomic_load(&interrupts) && !interrupts_work()) {
        atomic_store(&interrupts, false);
        ESP_LOGW(TAG, "PLAYER_BUTTONS,interrupts,self_test_failed,polling");
    }
    for (bool woken = false;;) {
        input_sample_hardware();
        if (woken) { input_notify(); woken = false; }
        if (!atomic_load(&interrupts) || inkboy_input_sampling_needed()) { vTaskDelay(pdMS_TO_TICKS(10)); continue; }
        arm(true);
        (void)ulTaskNotifyTake(pdTRUE, portMAX_DELAY);
        arm(false);
        woken = true;
    }
}

esp_err_t input_start_hardware_watch(void)
{
    const gpio_config_t buttons = {.pin_bit_mask = (1ULL << WS154_BTN_BOOT) | (1ULL << WS154_BTN_PWR),
        .mode = GPIO_MODE_INPUT, .pull_up_en = GPIO_PULLUP_ENABLE};
    esp_err_t error = gpio_config(&buttons);
    if (error) return error;
    inkboy_input_reset_sampling();
#ifdef INKBOY_DIAGNOSTICS
    diagnostics_start();
#endif
    if (!waiter && !(waiter = xSemaphoreCreateBinary())) return ESP_ERR_NO_MEM;
    /* The panel driver tolerates an installed service and then never uninstalls it. */
    esp_err_t isr = gpio_install_isr_service(0);
    if (isr == ESP_ERR_INVALID_STATE) isr = ESP_OK;
    if (!isr) isr = gpio_isr_handler_add(WS154_BTN_BOOT, button_isr, NULL);
    if (!isr) isr = gpio_isr_handler_add(WS154_BTN_PWR, button_isr, NULL);
    if (!isr) isr = gpio_isr_handler_add(WIRED_PAD_INT, button_isr, NULL);
    arm(false);
    atomic_store(&interrupts, isr == ESP_OK);
    if (isr) ESP_LOGW(TAG, "PLAYER_BUTTONS,interrupts,%s,polling", esp_err_to_name(isr));
    return xTaskCreate(watch_buttons, "player_buttons", 2048, NULL, 2, &watch_task) == pdPASS ? ESP_OK : ESP_ERR_NO_MEM;
}

bool input_connected(void) { return controller_connected(); }
uint32_t input_report_count(void) { return controller_reports(); }

void inkboy_input_delay(unsigned ms) { vTaskDelay(pdMS_TO_TICKS(ms)); }

void input_wait_release(void)
{
    while (controller_raw() || read_pin(WS154_BTN_BOOT) == 0 || read_pin(WS154_BTN_PWR) == 0) vTaskDelay(pdMS_TO_TICKS(20));
    vTaskDelay(pdMS_TO_TICKS(40));
    input_clear_events();
}

extern bool inkboy_mapping_valid(const uint8_t mapping[8]);
bool input_mapping_valid(void) { return inkboy_mapping_valid(mapping); }

bool inkboy_input_mapping_release(void)
{
    while (controller_raw() || read_pin(WS154_BTN_BOOT) == 0 || read_pin(WS154_BTN_PWR) == 0) {
        if (!controller_connected() || (input_hardware_event() >= INPUT_BACK)) return false;
        if (screen_service() < 0) return false;
        vTaskDelay(pdMS_TO_TICKS(10));
    }
    return true;
}

void inkboy_input_log_wait(unsigned step, const char *name) { ESP_LOGI(TAG, "MAP_WAIT,step,%u,control,%s", step, name); }
void inkboy_input_log_button(const char *name, uint8_t raw) { ESP_LOGI(TAG, "MAP_BUTTON,control,%s,raw,%02x", name, raw); }

bool inkboy_input_commit_mapping(const uint8_t candidate[8])
{
    esp_err_t error = nvs_set_blob(settings, "buttons", candidate, sizeof(mapping));
    if (!error) error = nvs_commit(settings);
    if (error) {
        (void)nvs_set_blob(settings, "buttons", mapping, sizeof(mapping));
        (void)nvs_commit(settings);
        return false;
    }
    memcpy(mapping, candidate, sizeof(mapping));
    ESP_LOGI(TAG, "MAP_SAVED");
    return true;
}

void input_remap(void)
{
    uint8_t old_mapping[8]; memcpy(old_mapping, mapping, sizeof(mapping));
    if (!input_calibrate()) memcpy(mapping, old_mapping, sizeof(mapping));
}

void input_load_mapping(nvs_handle_t nvs)
{
    settings = nvs;
    size_t map_size = sizeof(mapping);
    if (nvs_get_blob(settings, "buttons", mapping, &map_size) != ESP_OK || map_size != sizeof(mapping) || !input_mapping_valid())
        memset(mapping, 0, sizeof(mapping));
    if (!input_mapping_valid()) {
        /* Down=GPIO0, Left=1, Up=2, Right=3, Select=4, B=5, A=6, Start=7 on the
         * controller. A saved mapping wins and nothing is written here. */
        const uint8_t published_wiring[] = {0x40,0x20,0x10,0x80,0x08,0x02,0x04,0x01};
        memcpy(mapping, published_wiring, sizeof(mapping));
        ESP_LOGI(TAG, "PLAYER_MAPPING: using the published controller wiring");
    }
}
