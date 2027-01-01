// PCF85063 device lifetime is serialized by the existing clock driver.
// The SDK may supply a shared codec bus. Only delete buses created here.
use super::sdk::{
    CONFIG_FREERTOS_HZ, GPIO_MODE_OUTPUT, WS154_AMP_ENABLE, WS154_CODEC_RAIL, WS154_I2C_SCL,
    WS154_I2C_SDA,
};
use core::{
    ffi::{c_char, c_void},
    ptr::null_mut,
};
type Handle = *mut c_void;
static mut BUS: Handle = null_mut();
static mut RTC: Handle = null_mut();
static mut OWNED: bool = false;
use inkboy_core::i2c::{Bus, Device};
#[repr(C)]
struct Output {
    pins: u64,
    mode: u32,
    pullup: u32,
    pulldown: u32,
    interrupt: u32,
}
unsafe extern "C" {
    fn i2c_master_get_bus_handle(port: i32, out: *mut Handle) -> i32;
    fn i2c_new_master_bus(config: *const Bus, out: *mut Handle) -> i32;
    fn i2c_master_bus_add_device(bus: Handle, config: *const Device, out: *mut Handle) -> i32;
    fn i2c_master_bus_rm_device(device: Handle) -> i32;
    fn i2c_del_master_bus(bus: Handle) -> i32;
    fn i2c_master_transmit_receive(
        rtc: Handle,
        reg: *const u8,
        n: usize,
        buf: *mut u8,
        len: usize,
        ms: i32,
    ) -> i32;
    fn i2c_master_transmit(rtc: Handle, buf: *const u8, len: usize, ms: i32) -> i32;
    fn gpio_config(cfg: *const Output) -> i32;
    fn gpio_set_level(pin: i32, level: u32) -> i32;
    fn gpio_hold_dis(pin: i32) -> i32;
    fn vTaskDelay(ticks: u32);
    fn time(out: *mut i64) -> i64;
    fn settimeofday(tv: *const [i64; 2], tz: *const c_void) -> i32;
    fn esp_err_to_name(err: i32) -> *const c_char;
    fn esp_log_write(level: i32, tag: *const c_char, fmt: *const c_char, ...);
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_clock_open(reuse: bool) -> i32 {
    // SAFETY: The clock owner serializes setup and supplies writable handle slots for the synchronous SDK calls.
    unsafe {
        BUS = null_mut();
        RTC = null_mut();
        OWNED = false;
        if !reuse || i2c_master_get_bus_handle(0, &raw mut BUS) != 0 {
            let cfg = Bus::with_pullups(0, WS154_I2C_SDA as i32, WS154_I2C_SCL as i32);
            let err = i2c_new_master_bus(&cfg, &raw mut BUS);
            if err != 0 {
                return err;
            }
            OWNED = true;
        }
        let config = Device::seven_bit(0x51, 100000);
        i2c_master_bus_add_device(BUS, &config, &raw mut RTC)
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_clock_close() {
    // SAFETY: The clock owner ends transfers before removing the device and only deletes a bus it created.
    unsafe {
        if !RTC.is_null() {
            i2c_master_bus_rm_device(RTC);
        }
        if OWNED {
            i2c_del_master_bus(BUS);
        }
        RTC = null_mut();
        BUS = null_mut();
        OWNED = false;
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_clock_read(control: *mut u8, buf: *mut u8) -> i32 {
    // SAFETY: The caller retains the open RTC and provides one writable control byte and seven calendar bytes.
    unsafe {
        let err = i2c_master_transmit_receive(RTC, &0, 1, control, 1, 100);
        if err != 0 {
            return err;
        }
        i2c_master_transmit_receive(RTC, &4, 1, buf, 7, 100)
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_clock_write(buf: *const u8, n: usize) -> i32 {
    // SAFETY: The clock caller retains n readable bytes and the device until transmission completes.
    unsafe { i2c_master_transmit(RTC, buf, n, 100) }
}
fn rail(on: bool) {
    let amp = WS154_AMP_ENABLE as i32;
    let pin = WS154_CODEC_RAIL as i32;
    let cfg = Output {
        pins: 1 << amp | 1 << pin,
        mode: GPIO_MODE_OUTPUT as u32,
        pullup: 0,
        pulldown: 0,
        interrupt: 0,
    };
    // SAFETY: The GPIO descriptor lives through configuration. Level calls take scalar board pins.
    unsafe {
        gpio_set_level(amp, 0);
        gpio_set_level(pin, u32::from(!on));
        gpio_config(&cfg);
        gpio_hold_dis(amp);
        gpio_hold_dis(pin);
        gpio_set_level(pin, u32::from(!on));
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_clock_rail_retry() {
    rail(true);
    // SAFETY: The power sequence runs on a schedulable task outside a critical section.
    unsafe {
        vTaskDelay((30 * CONFIG_FREERTOS_HZ / 1000) as u32);
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_clock_rail_off() {
    rail(false)
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_clock_system_now() -> i64 {
    // SAFETY: A null output requests the timestamp only as a return value.
    unsafe { time(null_mut()) }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_clock_system_set(seconds: i64) {
    // SAFETY: The aligned time buffer holds seconds and zeroed subsecond storage. The timezone is optional.
    unsafe {
        settimeofday(&[seconds, 0], core::ptr::null());
    }
}
mod logging;
