//! I²C settings shared by the RTC and wired controller. The target compiler
//! checks these layouts in cmake/abi/checks.rs. The host models omit unused fields.
#[cfg(target_arch = "xtensa")]
use crate::target_abi::sdk::{I2C_ADDR_BIT_LEN_7, I2C_CLK_SRC_DEFAULT};
#[cfg(not(target_arch = "xtensa"))]
const I2C_CLK_SRC_DEFAULT: usize = 0;
#[cfg(not(target_arch = "xtensa"))]
const I2C_ADDR_BIT_LEN_7: usize = 0;

#[repr(C)]
pub struct Bus {
    port: i32,
    sda: i32,
    scl: i32,
    source: u32,
    glitch: u8,
    #[cfg(target_arch = "xtensa")]
    priority: i32,
    #[cfg(target_arch = "xtensa")]
    depth: usize,
    flags: u32,
}
impl Bus {
    pub fn with_pullups(port: i32, sda: i32, scl: i32) -> Self {
        Self {
            port,
            sda,
            scl,
            source: I2C_CLK_SRC_DEFAULT as u32,
            glitch: 7,
            #[cfg(target_arch = "xtensa")]
            priority: 0,
            #[cfg(target_arch = "xtensa")]
            depth: 0,
            flags: 1,
        }
    }
}
#[repr(C)]
pub struct Device {
    kind: u32,
    address: u16,
    speed: u32,
    #[cfg(target_arch = "xtensa")]
    wait: u32,
    #[cfg(target_arch = "xtensa")]
    flags: u32,
}
impl Device {
    pub fn seven_bit(address: u8, speed: u32) -> Self {
        Self {
            kind: I2C_ADDR_BIT_LEN_7 as u32,
            address: address.into(),
            speed,
            #[cfg(target_arch = "xtensa")]
            wait: 0,
            #[cfg(target_arch = "xtensa")]
            flags: 0,
        }
    }
}
#[cfg(target_arch = "xtensa")]
const _: () = {
    assert!(size_of::<Bus>() == 32 && core::mem::offset_of!(Bus, flags) == 28);
    assert!(size_of::<Device>() == 20 && core::mem::offset_of!(Device, speed) == 8);
};
