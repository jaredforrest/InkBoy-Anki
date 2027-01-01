//! The application initializes the bus before starting wired input sampling.
//! Keep the bus across retries, removing the previous device before scanning.
use crate::{
    gpio::{GpioConfig, gpio_config},
    i2c::{Bus, Device},
    player_log::player_log,
};
use core::{
    ffi::{c_char, c_void},
    ptr::null_mut,
    sync::atomic::{AtomicPtr, Ordering::SeqCst},
};

#[cfg(target_arch = "xtensa")]
use crate::target_abi::sdk::{
    GPIO_MODE_INPUT, GPIO_PULLUP_ENABLE, I2C_NUM_1, WIRED_PAD_INT, WIRED_PAD_SCL, WIRED_PAD_SDA,
};
#[cfg(not(target_arch = "xtensa"))]
mod host {
    pub const WIRED_PAD_INT: usize = 44;
    pub const WIRED_PAD_SDA: usize = 1;
    pub const WIRED_PAD_SCL: usize = 2;
    pub const I2C_NUM_1: usize = 1;
    pub const GPIO_MODE_INPUT: usize = 1;
    pub const GPIO_PULLUP_ENABLE: usize = 1;
}
#[cfg(not(target_arch = "xtensa"))]
use host::{
    GPIO_MODE_INPUT, GPIO_PULLUP_ENABLE, I2C_NUM_1, WIRED_PAD_INT, WIRED_PAD_SCL, WIRED_PAD_SDA,
};

type Handle = *mut c_void;
static BUS: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static DEVICE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
unsafe extern "C" {
    fn gpio_sleep_sel_dis(pin: i32) -> i32;
    fn i2c_new_master_bus(cfg: *const Bus, bus: *mut Handle) -> i32;
    fn i2c_master_bus_add_device(bus: Handle, cfg: *const Device, device: *mut Handle) -> i32;
    fn i2c_master_bus_rm_device(device: Handle) -> i32;
    fn i2c_master_transmit(device: Handle, buf: *const u8, len: usize, ms: i32) -> i32;
    #[cfg(target_arch = "xtensa")]
    fn i2c_master_transmit_receive(
        device: Handle,
        reg: *const u8,
        n: usize,
        buf: *mut u8,
        len: usize,
        ms: i32,
    ) -> i32;
    fn esp_err_to_name(error: i32) -> *const c_char;
}
pub(super) fn start() -> i32 {
    let irq = GpioConfig {
        mask: 1 << WIRED_PAD_INT,
        mode: GPIO_MODE_INPUT as i32,
        pullup: GPIO_PULLUP_ENABLE as i32,
        pulldown: 0,
        interrupt: 0,
    };
    let sda = WIRED_PAD_SDA as i32;
    let scl = WIRED_PAD_SCL as i32;
    // SAFETY: The complete interrupt descriptor lives through the SDK configuration call.
    let mut error = unsafe { gpio_config(&irq) };
    for pin in [sda, scl] {
        if error == 0 {
            // SAFETY: Both bus pins are scalar board assignments configured for I2C.
            error = unsafe { gpio_sleep_sel_dis(pin) };
        }
    }
    if error == 0 && BUS.load(SeqCst).is_null() {
        let cfg = Bus::with_pullups(I2C_NUM_1 as i32, sda, scl);
        let mut bus = null_mut();
        // SAFETY: The bus descriptor remains live until creation returns the handle through bus.
        error = unsafe { i2c_new_master_bus(&cfg, &mut bus) };
        if error == 0 {
            BUS.store(bus, SeqCst);
        }
    }
    error
}
pub(super) fn attach(address: u8) -> i32 {
    let config = Device::seven_bit(address, 400000);
    let mut device = null_mut();
    // SAFETY: The retained bus owns this device and device is an exclusive output slot.
    let error = unsafe { i2c_master_bus_add_device(BUS.load(SeqCst), &config, &mut device) };
    if error == 0 {
        DEVICE.store(device, SeqCst);
    }
    error
}
pub(super) fn detach() {
    let device = DEVICE.swap(null_mut(), SeqCst);
    if !device.is_null() {
        // SAFETY: The owner removed the device from its slot before unregistering it.
        unsafe {
            i2c_master_bus_rm_device(device);
        }
    }
}
pub(super) fn write(data: &[u8]) -> i32 {
    // SAFETY: The synchronous transfer borrows exactly the initialized bytes in data.
    unsafe { i2c_master_transmit(DEVICE.load(SeqCst), data.as_ptr(), data.len(), 20) }
}
#[cfg(not(target_arch = "xtensa"))]
unsafe extern "Rust" {
    fn wired_pad_transfer(device: Handle, command: &[u8], response: &mut [u8], timeout: i32)
    -> i32;
}
#[cfg(target_arch = "xtensa")]
unsafe fn wired_pad_transfer(
    device: Handle,
    command: &[u8],
    response: &mut [u8],
    timeout: i32,
) -> i32 {
    // SAFETY: The caller retains the device and both slices until the synchronous SDK transfer returns.
    unsafe {
        i2c_master_transmit_receive(
            device,
            command.as_ptr(),
            command.len(),
            response.as_mut_ptr(),
            response.len(),
            timeout,
        )
    }
}
pub(super) fn read(reg: u8, data: &mut [u8]) -> i32 {
    // SAFETY: The register byte and exclusive response slice outlive the blocking transaction.
    unsafe { wired_pad_transfer(DEVICE.load(SeqCst), &[reg], data, 20) }
}
pub(super) fn log(error: i32, address: u8) {
    // SAFETY: The address is widened for hexadecimal output and the error branch uses a static SDK name.
    unsafe {
        if error == 0 {
            player_log!(false, c"PLAYER_WIRED,address,0x%02x", u32::from(address));
        } else {
            player_log!(true, c"PLAYER_WIRED,start,%s", esp_err_to_name(error));
        }
    }
}
