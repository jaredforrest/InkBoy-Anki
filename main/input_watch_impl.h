#pragma once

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
