//! Exercise the same panel protocol and ABI marshalling as the target.
#[path = "../../../../main/gdem_panel.rs"]
mod panel;
#[path = "support/gdem_sdk.rs"]
mod sdk;
use panel::*;
use std::{
    cell::RefCell,
    ffi::{CStr, c_void},
    io::{self, Write},
};
type Device = *mut c_void;
static FRAME: [u8; sdk::GDEM_FRAME_BYTES] = {
    let mut data = [0; sdk::GDEM_FRAME_BYTES];
    let mut i = 0;
    while i < data.len() {
        data[i] = (i * 37) as u8;
        i += 1;
    }
    data
};
#[derive(Default)]
struct Trace {
    calls: u32,
    fail_at: u32,
    cutoff: u32,
    dc: u32,
    command: u8,
    pulses: u32,
    mode: u32,
    clock: i64,
}
thread_local! {static TRACE:RefCell<Trace>=RefCell::default();}
fn event(kind: char, a: i32, b: i32) -> i32 {
    println!("{kind} {a} {b}");
    TRACE.with_borrow_mut(|state| {
        state.calls += 1;
        if state.calls == state.fail_at { -1 } else { 0 }
    })
}
fn error(format: &CStr, _: &CStr, _: i32) {
    println!("E {}", format.to_str().unwrap());
}
#[unsafe(no_mangle)]
extern "C" fn esp_timer_get_time() -> i64 {
    TRACE.with_borrow(|s| s.clock)
}
#[unsafe(export_name = "vTaskDelay")]
extern "C" fn delay(ticks: u32) {
    println!("delay {ticks}");
    TRACE.with_borrow_mut(|s| s.clock += 1000 * i64::from(ticks));
}
#[unsafe(no_mangle)]
extern "C" fn gpio_set_level(pin: i32, level: u32) -> i32 {
    TRACE.with_borrow_mut(|s| match pin {
        10 => s.dc = level,
        6 if level != 0 => s.cutoff += 1,
        _ => {}
    });
    event('G', pin, level as i32)
}
#[unsafe(no_mangle)]
extern "C" fn gpio_set_direction(pin: i32, mode: i32) -> i32 {
    event('D', pin, mode)
}
#[unsafe(no_mangle)]
extern "C" fn gpio_get_level(pin: i32) -> i32 {
    assert_eq!(pin, 8);
    TRACE.with_borrow_mut(|s| match (s.mode, s.pulses) {
        (1, _) => 1,
        (2, _) | (_, 0) => 0,
        (3, _) => 1,
        _ => {
            s.pulses -= 1;
            1
        }
    })
}
fn device() -> Device {
    FRAME.as_ptr().cast_mut().cast()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn spi_bus_initialize(host: i32, cfg: *const c_void, dma: i32) -> i32 {
    assert_eq!(
        unsafe { *cfg.cast::<[i32; 6]>() },
        [13, -1, 12, -1, -1, 3800]
    );
    event('I', host, dma)
}
#[unsafe(no_mangle)]
extern "C" fn spi_bus_free(host: i32) -> i32 {
    event('F', host, 0)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn spi_bus_add_device(host: i32, cfg: *const c_void, dev: *mut Device) -> i32 {
    assert_eq!(unsafe { *cfg.cast::<[i32; 4]>() }, [10_000_000, 0, 11, 1]);
    let result = event('A', host, 11);
    if result == 0 {
        // SAFETY: Successful setup supplies a writable handle slot for the opaque device token.
        unsafe {
            *dev = device();
        }
    }
    result
}
#[unsafe(no_mangle)]
extern "C" fn spi_bus_remove_device(dev: Device) -> i32 {
    assert_eq!(dev, device());
    event('R', 0, 0)
}
fn check_data(cmd: u8, data: &[u8]) {
    match cmd {
        1 => assert_eq!(data, [151, 0, 0]),
        0x11 | 0x10 => assert_eq!(data, [1]),
        0x44 => assert_eq!(data, [0, 24]),
        0x45 => assert_eq!(data, [151, 0, 0, 0]),
        0x3c => assert!(matches!(data, [5] | [128])),
        0x18 => assert_eq!(data, [128]),
        0x4e => assert_eq!(data, [0]),
        0x4f => assert_eq!(data, [151, 0]),
        0x24 | 0x26 => assert_eq!(data, FRAME),
        0x22 => assert!(matches!(data, [255] | [247])),
        _ => panic!("unexpected command {cmd}"),
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn spi_device_polling_transmit(dev: Device, raw: *mut c_void) -> i32 {
    assert_eq!(dev, device());
    // SAFETY: The SDK fixture offsets match the aligned, zero-initialized transaction buffer.
    let tx = unsafe { &*raw.cast::<sdk::Transaction>() };
    assert_eq!(tx.length % 8, 0);
    assert_eq!(tx.hz, 0);
    // SAFETY: The synchronous SPI call borrows the transmitted slice for length bits.
    let bytes = unsafe { std::slice::from_raw_parts(tx.data, tx.length / 8) };
    let dc = TRACE.with_borrow_mut(|s| {
        if s.dc != 0 {
            check_data(s.command, bytes);
        } else {
            assert_eq!(bytes.len(), 1);
            s.command = bytes[0];
            assert!(
                [
                    0x12, 1, 0x11, 0x44, 0x45, 0x3c, 0x18, 0x4e, 0x4f, 0x24, 0x26, 0x22, 0x20, 0x10
                ]
                .contains(&s.command)
            );
            if s.command == 0x20 {
                s.pulses = 2;
            }
        }
        s.dc
    });
    io::stdout().write_all(bytes).unwrap();
    event('T', dc as i32, bytes.len() as i32)
}
fn scenario(fault: u32, busy: u32) {
    TRACE.with_borrow_mut(|s| {
        *s = Trace {
            fail_at: fault,
            mode: busy,
            ..Default::default()
        }
    });
    // SAFETY: Only this scenario controls panel state and the fake transport.
    let mut status = unsafe { gdem_panel_open() };
    for (full, seed) in [(true, true), (false, true), (true, false)] {
        if status == 0 {
            // SAFETY: The static 3800-byte frame remains live throughout this open panel transfer.
            status = unsafe { gdem_panel_refresh(&FRAME, Refresh { full, seed }) };
        }
    }
    // SAFETY: Close consumes the scenario's panel state even after a scripted transport fault.
    let result = unsafe { gdem_panel_close(status == 0) };
    assert_eq!(TRACE.with_borrow(|s| s.cutoff), 2);
    println!("end {fault} {busy} {status} {result}");
    match (fault, busy) {
        (0, 0) => assert_eq!((status, result), (0, 0)),
        (_, 0) => assert_ne!((status, result), (0, 0)),
        _ => assert_eq!(status, 0x107),
    }
}
fn main() {
    scenario(0, 0);
    let operations = TRACE.with_borrow(|s| s.calls);
    assert_eq!(operations, 157);
    for fault in 1..=operations {
        scenario(fault, 0);
    }
    for busy in 1..=3 {
        scenario(0, busy);
    }
    eprintln!(
        "Audited first-light transport with {operations} injected failures and three BUSY faults."
    );
}
