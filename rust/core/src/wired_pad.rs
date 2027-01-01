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

mod bus;
#[unsafe(no_mangle)]
pub extern "C" fn wired_pad_decode(port_a: u8, port_b: u8) -> u8 {
    (!port_a & 0x7f) | ((!port_b & 1) << 7)
}
fn find_chip() -> i32 {
    let bank_reset = [0x05, 0];
    for address in 0x20..=0x27 {
        let error = bus::attach(address);
        if error != 0 {
            return error;
        }
        if bus::write(&bank_reset) == 0 {
            ADDRESS.store(address, SeqCst);
            return 0;
        }
        bus::detach();
    }
    NOT_FOUND
}
fn configure() -> i32 {
    let mut error = bus::write(&CONFIGURATION);
    let mut iocon = 0;
    if error == 0 {
        error = bus::read(0x0a, core::slice::from_mut(&mut iocon));
    }
    if error == 0 && iocon != 0x40 {
        error = -1;
    }
    if error == 0 {
        let mut pressed = 0;
        // SAFETY: The device is configured and pressed is a local writable byte for the initial read.
        error = unsafe { wired_pad_read(&mut pressed) };
    }
    error
}
#[unsafe(no_mangle)]
pub extern "C" fn wired_pad_start() -> i32 {
    let mut error = bus::start();
    bus::detach();
    if error == 0 {
        error = find_chip();
    }
    if error == 0 {
        error = configure();
    }
    if error == 0 {
        ACTIVE.store(true, SeqCst);
    }
    bus::log(error, ADDRESS.load(SeqCst));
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
    let error = bus::read(0x12, &mut ports);
    if error == 0 {
        // SAFETY: The caller supplies a writable byte for the decoded report after a successful transfer.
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
