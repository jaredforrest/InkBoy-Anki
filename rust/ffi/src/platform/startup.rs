use super::sdk::*;
use core::ffi::c_char;
#[repr(C)]
struct Input {
    mask: u64,
    mode: u32,
    pull: u32,
    down: u32,
    interrupt: u32,
}
unsafe extern "C" {
    fn esp_reset_reason() -> usize;
    fn usb_sd_take_boot_request() -> bool;
    fn usb_sd_run();
    fn esp_log_write(level: i32, tag: *const c_char, format: *const c_char, ...);
    fn esp_err_to_name(code: i32) -> *const c_char;
    fn power_enable_battery() -> i32;
    fn gpio_deep_sleep_hold_dis();
    fn gpio_hold_dis(pin: i32) -> i32;
    fn rtc_gpio_deinit(pin: i32) -> i32;
    fn gpio_config(config: *const Input) -> i32;
    fn gpio_get_level(pin: i32) -> i32;
    fn vTaskDelay(ticks: u32);
    fn input_start_hardware_watch() -> i32;
    fn nvs_flash_init() -> i32;
    fn nvs_open(name: *const c_char, mode: i32, out: *mut u32) -> i32;
    fn input_load_mapping(handle: u32);
    fn controller_load(handle: u32);
    fn controller_transport() -> u32;
    fn orientation_set(rotated: bool);
    fn controller_request_console();
    fn settings_ui_init(handle: u32);
    fn display_preset_load_active() -> i32;
    fn settings_ui_load_display();
    fn gray_settings_ui_load();
    fn settings_ui_load_toggles();
    fn settings_ui_sound_enabled() -> bool;
    fn clock_init();
    fn clock_now(out: *mut i64) -> bool;
    fn gb_emulator_set_clock(clock: unsafe extern "C" fn(*mut i64) -> bool);
    fn game_audio_init(rate: u32) -> i32;
    fn game_audio_set_enabled(enabled: bool);
    fn controller_start() -> i32;
    fn game_session_start() -> bool;
    fn screen_message(
        title: *const c_char,
        a: *const c_char,
        b: *const c_char,
        footer: *const c_char,
    ) -> bool;
    fn input_wait_release();
    #[cfg(feature = "physical-test")]
    fn hardware_probe_run();
    #[cfg(not(feature = "physical-test"))]
    fn inkboy_player_loop();
}
fn initialize() -> Option<u32> {
    let pin = WS154_BTN_BOOT as i32;
    let boot = Input {
        mask: 1 << pin,
        mode: GPIO_MODE_INPUT as u32,
        pull: GPIO_PULLUP_ENABLE as u32,
        down: 0,
        interrupt: 0,
    };
    unsafe {
        let error = power_enable_battery();
        gpio_deep_sleep_hold_dis();
        gpio_hold_dis(WS154_EPD_PWR as i32);
        rtc_gpio_deinit(pin);
        if error != 0 || gpio_config(&boot) != 0 {
            return None;
        }
        // Consume wake presses before enabling menu input. Never erase NVS on failure.
        while gpio_get_level(pin) == 0 {
            vTaskDelay((CONFIG_FREERTOS_HZ / 50) as u32);
        }
        if input_start_hardware_watch() != 0 || nvs_flash_init() != 0 {
            return None;
        }
        let mut settings = 0;
        (nvs_open(c"gamepad".as_ptr(), 1, &mut settings) == 0).then_some(settings)
    }
}
fn configure(settings: u32) {
    unsafe {
        input_load_mapping(settings);
        controller_load(settings);
        orientation_set(controller_transport() == 2);
        if gpio_get_level(WS154_BTN_PWR as i32) == 0 {
            controller_request_console();
        }
        settings_ui_init(settings);
        display_preset_load_active();
        settings_ui_load_display();
        gray_settings_ui_load();
        settings_ui_load_toggles();
        let sound = settings_ui_sound_enabled();
        // Release port 0 before starting audio.
        clock_init();
        gb_emulator_set_clock(clock_now);
        let err = game_audio_init(GB_AUDIO_SAMPLE_RATE as u32);
        game_audio_set_enabled(sound);
        esp_log_write(
            3,
            c"player".as_ptr(),
            c"PLAYER_SOUND,enabled,%u\n".as_ptr(),
            sound as u32,
        );
        if err != 0 {
            esp_log_write(
                2,
                c"player".as_ptr(),
                c"AUDIO_UNAVAILABLE,error,%d\n".as_ptr(),
                err,
            );
        }
    }
}
fn run() {
    unsafe {
        let Some(handle) = initialize() else {
            screen_message(
                c"STARTUP ERROR".as_ptr(),
                c"RESET TO RETRY".as_ptr(),
                c"CHECK USB LOG".as_ptr(),
                c"".as_ptr(),
            );
            return;
        };
        configure(handle);
        // Reserve RAM for the controller and emulator before the first display.
        let err = controller_start();
        if err != 0 {
            esp_log_write(
                1,
                c"player".as_ptr(),
                c"PLAYER_CONTROLLER_START_FAILED,error,%s\n".as_ptr(),
                esp_err_to_name(err),
            );
        }
        if err != 0 || !game_session_start() {
            screen_message(
                c"STARTUP ERROR".as_ptr(),
                c"CANNOT START PLAYER".as_ptr(),
                c"CHECK USB LOG".as_ptr(),
                c"RESET TO RETRY".as_ptr(),
            );
            return;
        }
        if !screen_message(
            c"ON".as_ptr(),
            c"STARTING GAME BOY".as_ptr(),
            c"LOADING MENU".as_ptr(),
            c"".as_ptr(),
        ) {
            return;
        }
        input_wait_release();
        #[cfg(feature = "physical-test")]
        hardware_probe_run();
        #[cfg(not(feature = "physical-test"))]
        {
            inkboy_player_loop();
            esp_log_write(
                1,
                c"player".as_ptr(),
                c"Player stopped; panel off. Reset required.\n".as_ptr(),
            );
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn app_main() {
    unsafe {
        let reason = esp_reset_reason();
        let usb = usb_sd_take_boot_request();
        // A crash must never create an unattended refresh/reboot loop.
        if matches!(
            reason,
            ESP_RST_PANIC | ESP_RST_INT_WDT | ESP_RST_TASK_WDT | ESP_RST_WDT | ESP_RST_BROWNOUT
        ) {
            esp_log_write(
                1,
                c"inkboy".as_ptr(),
                c"Reset reason %d: refusing automatic start after a crash; power-cycle to retry\n"
                    .as_ptr(),
                reason as i32,
            );
            return;
        }
        if usb {
            usb_sd_run();
            return;
        }
        run()
    }
}
