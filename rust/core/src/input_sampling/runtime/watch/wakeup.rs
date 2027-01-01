use super::{ESP_SLEEP_WAKEUP_GPIO, INTERRUPTS, LOW, PINS, SeqCst, wired};

unsafe extern "C" {
    fn gpio_wakeup_disable(pin: i32) -> i32;
    fn gpio_wakeup_enable(pin: i32, kind: i32) -> i32;
    fn esp_sleep_disable_wakeup_source(kind: i32) -> i32;
    fn esp_sleep_enable_gpio_wakeup() -> i32;
}

#[unsafe(no_mangle)]
extern "C" fn input_sleep_wakeup(on: bool) -> i32 {
    if !INTERRUPTS.load(SeqCst) {
        return 0x103;
    }
    // SAFETY: Startup has registered the board inputs, and only the GPIO wake source is selected.
    unsafe {
        if !on {
            let err = gpio_wakeup_disable(PINS[0]);
            let mut other = gpio_wakeup_disable(PINS[1]);
            if wired() && other == 0 {
                other = gpio_wakeup_disable(PINS[2]);
            }
            esp_sleep_disable_wakeup_source(ESP_SLEEP_WAKEUP_GPIO as i32);
            return if err != 0 { err } else { other };
        }
        let mut err = 0;
        for (i, pin) in PINS.into_iter().enumerate() {
            if err != 0 || (i == 2 && !wired()) {
                break;
            }
            err = gpio_wakeup_enable(pin, LOW);
        }
        if err == 0 {
            err = esp_sleep_enable_gpio_wakeup();
        }
        if err != 0 {
            input_sleep_wakeup(false);
        }
        err
    }
}
