//! MCP23017 register model for the isolated host controller tests.
use std::ffi::c_char;
unsafe extern "C" {
    fn host_trace(format: *const c_char, ...);
    static mut host_gpio_level: [i32; 48];
    fn host_gpio_drive(pin: i32, level: i32);
}
#[repr(C)]
pub struct BusConfig {
    port: i32,
    sda: i32,
    scl: i32,
    clock: i32,
    glitch: u8,
    flags: u32,
}
#[repr(C)]
pub struct DeviceConfig {
    address_length: i32,
    address: u16,
    speed: u32,
}
#[unsafe(no_mangle)]
pub static mut fake_restarts: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_mcp_reads: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_mcp_configs: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_mcp_attempts: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_mcp_present: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_mcp_read_fails: bool = false;
#[unsafe(no_mangle)]
pub static mut fake_mcp_bus_port: i32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_mcp_sda: i32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_mcp_scl: i32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_mcp_regs: [u8; 22] = [0; 22];
static mut PINS: u16 = 0xffff;
static mut SEEN: u16 = 0xffff;
static mut BUS: i32 = 0;
static mut DEVICES: [u32; 8] = [0; 8];
static mut NEXT: usize = 0;
const INVALID_STATE: i32 = 0x103;
#[unsafe(no_mangle)]
pub extern "C" fn esp_restart() {
    // SAFETY: The restart trace takes no arguments and the fixture owns the restart count.
    unsafe {
        host_trace(c"esp_restart".as_ptr());
        fake_restarts += 1;
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn gpio_sleep_sel_dis(pin: i32) -> i32 {
    // SAFETY: The GPIO pin is an integer matching the sole %d conversion.
    unsafe { host_trace(c"gpio_sleep_sel_dis(%d)".as_ptr(), pin) };
    0
}
fn interrupt() -> i32 {
    // SAFETY: The fixture thread reads the two interrupt masks from its 22-byte register bank.
    unsafe {
        let enabled = u16::from_le_bytes([fake_mcp_regs[4], fake_mcp_regs[5]]);
        i32::from((PINS ^ SEEN) & enabled == 0)
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn fake_mcp_pins(levels: u16) {
    // SAFETY: Only this simulated GPIO source sets the pins and recomputes the interrupt level.
    unsafe {
        PINS = levels;
        host_gpio_drive(44, interrupt())
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn fake_mcp_reset(present: u32) {
    // SAFETY: Reset initializes the register bank and GPIO state before any bus operations.
    unsafe {
        fake_restarts = 0;
        fake_mcp_reads = 0;
        fake_mcp_configs = 0;
        fake_mcp_attempts = 0;
        fake_mcp_present = present;
        fake_mcp_read_fails = false;
        fake_mcp_regs = [0; 22];
        fake_mcp_regs[0] = 255;
        fake_mcp_regs[1] = 255;
        PINS = 0xffff;
        SEEN = 0xffff;
        NEXT = 0;
        host_gpio_level[44] = 1;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn i2c_new_master_bus(config: *const BusConfig, out: *mut *mut i32) -> i32 {
    // SAFETY: The ABI supplies a readable bus config and an output slot for the static bus handle.
    unsafe {
        fake_mcp_bus_port = (*config).port;
        fake_mcp_sda = (*config).sda;
        fake_mcp_scl = (*config).scl;
        *out = &raw mut BUS;
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn i2c_del_master_bus(_: *mut i32) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn i2c_master_bus_add_device(
    _: *mut i32,
    config: *const DeviceConfig,
    out: *mut *mut u32,
) -> i32 {
    // SAFETY: The caller supplies config and output storage and NEXT wraps within eight devices.
    unsafe {
        if (*config).speed != 400000 {
            return 0x102;
        }
        DEVICES[NEXT] = (*config).address.into();
        *out = &raw mut DEVICES[NEXT];
        NEXT = (NEXT + 1) % 8;
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn i2c_master_bus_rm_device(_: *mut u32) -> i32 {
    0
}

fn answers(address: u32) -> bool {
    // SAFETY: The fixture thread owns this mask and the checked address selects one of eight bits.
    (0x20..=0x27).contains(&address) && unsafe { fake_mcp_present & (1 << (address - 0x20)) != 0 }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn i2c_master_transmit(
    device: *mut u32,
    data: *const u8,
    size: usize,
    _: i32,
) -> i32 {
    // SAFETY: The device names a static handle and data spans size bytes, with register writes bounded.
    unsafe {
        fake_mcp_attempts += 1;
        if !answers(*device) {
            return INVALID_STATE;
        }
        if size > 2 {
            fake_mcp_configs += 1;
        }
        for i in 1..size {
            let index = *data as usize + i - 1;
            if index >= 22 {
                break;
            }
            fake_mcp_regs[index] = *data.add(i);
        }
        host_gpio_level[44] = interrupt();
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe fn wired_pad_transfer(
    device: *mut std::ffi::c_void,
    command: &[u8],
    response: &mut [u8],
    timeout: i32,
) -> i32 {
    assert_eq!(timeout, 20);
    let [register] = command else {
        return INVALID_STATE;
    };
    // SAFETY: The fixture owns the static model and gives each attached device a live u32 address.
    unsafe {
        if !answers(*device.cast::<u32>()) {
            return INVALID_STATE;
        }
        if *register != 0x12 {
            for (i, byte) in response.iter_mut().enumerate() {
                *byte = fake_mcp_regs[*register as usize + i];
            }
            return 0;
        }
        fake_mcp_reads += 1;
        if fake_mcp_read_fails {
            return 0x107;
        }
        let pins = PINS.to_le_bytes();
        assert!(response.len() <= pins.len());
        response.copy_from_slice(&pins[..response.len()]);
        SEEN = PINS;
        host_gpio_level[44] = interrupt();
    }
    0
}
