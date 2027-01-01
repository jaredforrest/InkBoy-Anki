//! ESP-IDF transport. Structure sizes and member offsets come from the active
//! toolchain's SDK headers. All other fields (including SPI mode) stay zero.
use crate::sdk::{
    BUS_CLK, BUS_HD, BUS_MAX, BUS_MISO, BUS_MOSI, BUS_SIZE, BUS_WP, CONFIG_FREERTOS_HZ, DEVICE_CS,
    DEVICE_HZ, DEVICE_QUEUE, DEVICE_SIZE, GDEM_FRAME_BYTES, SPI_DMA_CH_AUTO, SPI2_HOST, TX_DATA,
    TX_LENGTH, TX_SIZE, WS154_EPD_BUSY, WS154_EPD_CLK, WS154_EPD_CS, WS154_EPD_DC, WS154_EPD_MOSI,
};
use core::ffi::{CStr, c_void};

#[cfg(target_os = "none")]
type Text = *const core::ffi::c_char;
pub(super) type Device = *mut c_void;
pub(super) type Status = Result<(), i32>;
const HOST: i32 = SPI2_HOST as i32;

unsafe extern "C" {
    fn esp_timer_get_time() -> i64;
    fn vTaskDelay(ticks: u32);
    fn gpio_get_level(pin: i32) -> i32;
    fn gpio_set_level(pin: i32, level: u32) -> i32;
    fn gpio_set_direction(pin: i32, mode: i32) -> i32;
    fn spi_bus_initialize(host: i32, config: *const c_void, dma: i32) -> i32;
    fn spi_bus_add_device(host: i32, config: *const c_void, dev: *mut Device) -> i32;
    fn spi_device_polling_transmit(dev: Device, transaction: *mut c_void) -> i32;
    fn spi_bus_remove_device(dev: Device) -> i32;
    fn spi_bus_free(host: i32) -> i32;
    #[cfg(target_os = "none")]
    fn esp_log_write(level: i32, tag: Text, format: Text, ...);
    #[cfg(target_os = "none")]
    fn esp_err_to_name(error: i32) -> Text;
}

pub(super) fn error(format: &CStr, operation: &CStr, status: i32) {
    #[cfg(target_os = "none")]
    // SAFETY: The reviewed formats take two strings. Both the operation and SDK error name are terminated.
    unsafe {
        esp_log_write(
            1,
            c"gdem0189t61".as_ptr(),
            format.as_ptr(),
            operation.as_ptr(),
            esp_err_to_name(status),
        );
    }
    #[cfg(not(target_os = "none"))]
    crate::error(format, operation, status);
}
fn checked(code: i32) -> Status {
    if code == 0 { Ok(()) } else { Err(code) }
}
pub(super) fn now() -> i64 {
    // SAFETY: The SDK monotonic timer returns microseconds by value.
    unsafe { esp_timer_get_time() }
}
pub(super) fn delay(ms: usize) {
    // SAFETY: The owning task can yield while waiting for the controller outside any critical section.
    unsafe { vTaskDelay((ms * CONFIG_FREERTOS_HZ / 1000) as u32) }
}
pub(super) fn tick() {
    // SAFETY: Busy polling runs on the sole panel task with the RTOS scheduler active.
    unsafe { vTaskDelay(1) }
}
pub(super) fn busy() -> bool {
    // SAFETY: The scalar input is the board busy pin configured by panel startup.
    unsafe { gpio_get_level(WS154_EPD_BUSY as i32) != 0 }
}
pub(super) fn level(pin: usize, high: bool) -> Status {
    // SAFETY: The panel supplies board GPIO numbers and the level is a single bit.
    checked(unsafe { gpio_set_level(pin as i32, high as u32) })
}
pub(super) fn direction(pin: usize, mode: usize) -> Status {
    // SAFETY: Direction and pin are SDK scalar values and no storage is retained.
    checked(unsafe { gpio_set_direction(pin as i32, mode as i32) })
}

#[repr(C, align(8))]
struct Buffer<const N: usize>([u8; N]);
impl<const N: usize> Buffer<N> {
    fn set(&mut self, offset: usize, value: i32) {
        self.0[offset..offset + 4].copy_from_slice(&value.to_ne_bytes());
    }
    fn ptr(&self) -> *const c_void {
        self.0.as_ptr().cast()
    }
}
pub(super) fn initialize() -> Status {
    let mut bus = Buffer([0; BUS_SIZE]);
    bus.set(BUS_MOSI, WS154_EPD_MOSI as i32);
    bus.set(BUS_MISO, -1);
    bus.set(BUS_CLK, WS154_EPD_CLK as i32);
    bus.set(BUS_WP, -1);
    bus.set(BUS_HD, -1);
    bus.set(BUS_MAX, GDEM_FRAME_BYTES as i32);
    // SAFETY: The aligned bus buffer uses generated SDK field offsets and lives through initialization.
    checked(unsafe { spi_bus_initialize(HOST, bus.ptr(), SPI_DMA_CH_AUTO as i32) })
}
pub(super) fn add(dev: &mut Device) -> Status {
    let mut config = Buffer([0; DEVICE_SIZE]);
    config.set(DEVICE_HZ, 10_000_000);
    config.set(DEVICE_CS, WS154_EPD_CS as i32);
    config.set(DEVICE_QUEUE, 1);
    // SAFETY: The device descriptor survives registration and dev is an exclusive output slot.
    checked(unsafe { spi_bus_add_device(HOST, config.ptr(), dev) })
}
pub(super) fn transmit(dev: Device, data: bool, bytes: &[u8]) -> Status {
    level(WS154_EPD_DC, data)?;
    let mut tx = Buffer([0; TX_SIZE]);
    const {
        assert!(
            TX_LENGTH + size_of::<usize>() <= TX_SIZE
                && TX_DATA + size_of::<*const u8>() <= TX_SIZE
        );
    }
    let raw = tx.0.as_mut_ptr();
    // The synchronous SDK call completes before either buffer goes out of scope.
    // SAFETY: The bounds above cover both unaligned fields. The blocking transmit retains neither buffer.
    unsafe {
        raw.add(TX_LENGTH)
            .cast::<usize>()
            .write_unaligned(bytes.len() * 8);
        raw.add(TX_DATA)
            .cast::<*const u8>()
            .write_unaligned(bytes.as_ptr());
        checked(spi_device_polling_transmit(dev, raw.cast()))
    }
}
pub(super) fn remove(dev: Device) -> Status {
    // SAFETY: The panel owner removes its registered device only after all blocking transfers return.
    checked(unsafe { spi_bus_remove_device(dev) })
}
pub(super) fn release() -> Status {
    // SAFETY: The panel owner releases its SPI host after detaching its device.
    checked(unsafe { spi_bus_free(HOST) })
}
