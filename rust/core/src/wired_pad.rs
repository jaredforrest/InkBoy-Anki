//! MCP23017 register protocol and the debounced wired controller report.
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::SeqCst};

const NOT_FOUND: i32 = 0x105;
const CONFIGURATION: [u8; 15] = [
    0x00, 0xff, 0xff, 0x00, 0x00, 0x7f, 0x01, 0, 0, 0, 0, 0x40, 0x40, 0xff, 0xff,
];
static ACTIVE: AtomicBool = AtomicBool::new(false);
static ADDRESS: AtomicU8 = AtomicU8::new(0);
static SETTLED: AtomicU8 = AtomicU8::new(0);
static REPORTS: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" {
    fn inkboy_wired_bus_start() -> i32;
    fn inkboy_wired_attach(address: u8) -> i32;
    fn inkboy_wired_detach();
    fn inkboy_wired_write(data: *const u8, len: usize) -> i32;
    fn inkboy_wired_read(register: u8, data: *mut u8, len: usize) -> i32;
    fn inkboy_wired_log(error: i32, address: u8);
}
#[unsafe(no_mangle)]
pub extern "C" fn wired_pad_decode(port_a: u8, port_b: u8) -> u8 {
    (!port_a & 0x7f) | ((!port_b & 1) << 7)
}
fn find_chip() -> i32 {
    let bank_reset = [0x05, 0];
    for address in 0x20..=0x27 {
        let error = unsafe { inkboy_wired_attach(address) };
        if error != 0 {
            return error;
        }
        if unsafe { inkboy_wired_write(bank_reset.as_ptr(), bank_reset.len()) } == 0 {
            ADDRESS.store(address, SeqCst);
            return 0;
        }
        unsafe {
            inkboy_wired_detach();
        }
    }
    NOT_FOUND
}
fn configure() -> i32 {
    let mut error = unsafe { inkboy_wired_write(CONFIGURATION.as_ptr(), CONFIGURATION.len()) };
    let mut iocon = 0;
    if error == 0 {
        error = unsafe { inkboy_wired_read(0x0a, &mut iocon, 1) };
    }
    if error == 0 && iocon != 0x40 {
        error = -1;
    }
    if error == 0 {
        let mut pressed = 0;
        error = unsafe { wired_pad_read(&mut pressed) };
    }
    error
}
#[unsafe(no_mangle)]
pub extern "C" fn wired_pad_start() -> i32 {
    let mut error = unsafe { inkboy_wired_bus_start() };
    unsafe {
        inkboy_wired_detach();
    }
    if error == 0 {
        error = find_chip();
    }
    if error == 0 {
        error = configure();
    }
    if error == 0 {
        ACTIVE.store(true, SeqCst);
    }
    unsafe {
        inkboy_wired_log(error, ADDRESS.load(SeqCst));
    }
    error
}
#[unsafe(no_mangle)]
pub extern "C" fn wired_pad_active() -> bool {
    ACTIVE.load(SeqCst)
}
#[unsafe(no_mangle)]
pub extern "C" fn wired_pad_address() -> u8 {
    ADDRESS.load(SeqCst)
}
/// # Safety
/// The result must point to a writable byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wired_pad_read(pressed: *mut u8) -> i32 {
    let mut ports = [0; 2];
    let error = unsafe { inkboy_wired_read(0x12, ports.as_mut_ptr(), ports.len()) };
    if error == 0 {
        unsafe {
            pressed.write(wired_pad_decode(ports[0], ports[1]));
        }
    }
    error
}
#[unsafe(no_mangle)]
pub extern "C" fn wired_pad_publish(pressed: u8) {
    if SETTLED.swap(pressed, SeqCst) != pressed {
        REPORTS.fetch_add(1, SeqCst);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn wired_pad_mask() -> u8 {
    SETTLED.load(SeqCst)
}
#[unsafe(no_mangle)]
pub extern "C" fn wired_pad_reports() -> u32 {
    REPORTS.load(SeqCst)
}
