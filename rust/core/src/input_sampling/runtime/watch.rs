#[cfg(target_arch = "xtensa")]
use crate::target_abi::sdk::{ESP_SLEEP_WAKEUP_GPIO, GPIO_INTR_HIGH_LEVEL, GPIO_INTR_LOW_LEVEL};
use super::{
    AtomicBool, Handle, PINS, SeqCst, WAITER, c_char, gpio_get_level, inkboy_input_delay,
    input_notify, ptr, rtos, ticks,
};
use crate::input_sampling::{
    inkboy_input_button_raw, inkboy_input_reset_sampling, inkboy_input_sampling_needed,
    input_sample_hardware,
};
static INTERRUPTS: AtomicBool = AtomicBool::new(false);
#[cfg(not(target_arch = "xtensa"))]
mod fake {
    pub const GPIO_INTR_LOW_LEVEL: usize = 4;
    pub const GPIO_INTR_HIGH_LEVEL: usize = 5;
    pub const ESP_SLEEP_WAKEUP_GPIO: usize = 7;
}
#[cfg(not(target_arch = "xtensa"))]
use fake::{ESP_SLEEP_WAKEUP_GPIO, GPIO_INTR_HIGH_LEVEL, GPIO_INTR_LOW_LEVEL};
const LOW: i32 = GPIO_INTR_LOW_LEVEL as i32;
const HIGH: i32 = GPIO_INTR_HIGH_LEVEL as i32;
#[repr(C)]
struct Pins {
    mask: u64,
    mode: i32,
    up: i32,
    down: i32,
    intr: i32,
}
crate::target_abi::layout!(Pins, GPIO_CONFIG_T_SIZE, GPIO_CONFIG_T_ALIGN, mask => GPIO_CONFIG_T_pin_bit_mask,
    mode => GPIO_CONFIG_T_mode, up => GPIO_CONFIG_T_pull_up_en, down => GPIO_CONFIG_T_pull_down_en,
    intr => GPIO_CONFIG_T_intr_type,);
unsafe extern "C" {
    fn gpio_config(config: *const Pins) -> i32;
    fn gpio_intr_disable(pin: i32) -> i32;
    fn gpio_intr_enable(pin: i32) -> i32;
    fn gpio_set_intr_type(pin: i32, kind: i32) -> i32;
    fn gpio_wakeup_disable(pin: i32) -> i32;
    fn gpio_wakeup_enable(pin: i32, kind: i32) -> i32;
    fn esp_sleep_disable_wakeup_source(kind: i32) -> i32;
    fn esp_sleep_enable_gpio_wakeup() -> i32;
    fn gpio_install_isr_service(flags: i32) -> i32;
    fn gpio_isr_handler_add(pin: i32, handler: extern "C" fn(Handle), arg: Handle) -> i32;
    fn esp_err_to_name(code: i32) -> *const c_char;
    #[cfg(feature = "diagnostics")]
    fn diagnostics_start();
    #[cfg(not(target_arch = "xtensa"))]
    fn inkboy_host_stop_sampling() -> bool;
}
fn wired() -> bool {
    unsafe { super::super::wired_pad_active() }
}
extern "C" fn button_isr(_: Handle) {
    for pin in PINS {
        unsafe {
            gpio_intr_disable(pin);
        }
    }
    rtos::interrupt(true);
}
#[unsafe(no_mangle)]
extern "C" fn input_notify_from_isr() {
    rtos::interrupt(false)
}
fn enable(pin: i32, high: bool) {
    unsafe {
        gpio_set_intr_type(pin, if high { HIGH } else { LOW });
        gpio_intr_enable(pin);
    }
}
fn arm(on: bool) {
    for (i, pin) in PINS.into_iter().enumerate() {
        if !on || (i == 2 && !wired()) {
            unsafe {
                gpio_intr_disable(pin);
            }
            continue;
        }
        enable(pin, i < 2 && inkboy_input_button_raw(i as u32));
    }
}
#[unsafe(no_mangle)]
extern "C" fn input_sleep_wakeup(on: bool) -> i32 {
    if !INTERRUPTS.load(SeqCst) {
        return 0x103;
    }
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
fn verify_interrupt() {
    if !INTERRUPTS.load(SeqCst) {
        return;
    }
    enable(PINS[0], unsafe { gpio_get_level(PINS[0]) != 0 });
    let fired = rtos::wait(ticks(50)) > 0;
    arm(false);
    if !fired {
        INTERRUPTS.store(false, SeqCst);
        log!(
            b'W',
            c"player",
            c"PLAYER_BUTTONS,interrupts,self_test_failed,polling"
        );
    }
}
extern "C" fn watch(_: Handle) {
    verify_interrupt();
    let mut woken = false;
    loop {
        input_sample_hardware();
        if woken {
            input_notify();
            woken = false;
        }
        if !INTERRUPTS.load(SeqCst) || inkboy_input_sampling_needed() {
            inkboy_input_delay(10);
            #[cfg(not(target_arch = "xtensa"))]
            if unsafe { inkboy_host_stop_sampling() } {
                return;
            }
            continue;
        }
        arm(true);
        rtos::wait(u32::MAX);
        arm(false);
        woken = true;
    }
}
#[unsafe(no_mangle)]
extern "C" fn input_start_hardware_watch() -> i32 {
    let pins = Pins {
        mask: (1 << PINS[0]) | (1 << PINS[1]),
        mode: 1,
        up: 1,
        down: 0,
        intr: 0,
    };
    let err = unsafe { gpio_config(&pins) };
    if err != 0 {
        return err;
    }
    inkboy_input_reset_sampling();
    #[cfg(feature = "diagnostics")]
    unsafe {
        diagnostics_start()
    }
    if WAITER.load(SeqCst).is_null() {
        let h = rtos::binary();
        if h.is_null() {
            return 0x101;
        }
        WAITER.store(h, SeqCst);
    }
    let mut err = unsafe { gpio_install_isr_service(0) };
    if err == 0x103 {
        err = 0
    }
    for pin in PINS {
        if err == 0 {
            err = unsafe { gpio_isr_handler_add(pin, button_isr, ptr::null_mut()) };
        }
    }
    arm(false);
    INTERRUPTS.store(err == 0, SeqCst);
    if err != 0 {
        let name = unsafe { esp_err_to_name(err) };
        log!(
            b'W',
            c"player",
            c"PLAYER_BUTTONS,interrupts,%s,polling",
            name
        );
    }
    if rtos::start(watch) { 0 } else { 0x101 }
}
