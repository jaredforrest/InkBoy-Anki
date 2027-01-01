//! GDEM0189T61 first light. Use only the vendor OTP waveforms.
#[path = "gdem_spi.rs"]
mod spi;
use crate::sdk::{
    ESP_ERR_TIMEOUT, GDEM_FRAME_BYTES, GPIO_MODE_INPUT, GPIO_MODE_OUTPUT, WS154_EPD_BUSY,
    WS154_EPD_CLK, WS154_EPD_CS, WS154_EPD_DC, WS154_EPD_MOSI, WS154_EPD_PWR, WS154_EPD_RST,
};
use core::{ffi::CStr, ptr};
use spi::{Status, delay, direction, level};
struct Refresh {
    full: bool,
    seed: bool,
}

struct Panel {
    device: spi::Device,
    bus_open: bool,
    panel_on: bool,
    refreshed: bool,
}
static mut PANEL: Panel = Panel {
    device: ptr::null_mut(),
    bus_open: false,
    panel_on: false,
    refreshed: false,
};

fn idle(ms: i64) -> Status {
    let end = spi::now() + ms * 1000;
    while spi::busy() {
        if spi::now() >= end {
            spi::error(c"BUSY timeout", c"", ESP_ERR_TIMEOUT as i32);
            return Err(ESP_ERR_TIMEOUT as i32);
        }
        delay(10);
    }
    Ok(())
}
impl Panel {
    fn write(&self, cmd: u8, data: &[u8]) -> Status {
        idle(10_000)?;
        spi::transmit(self.device, false, &[cmd])?;
        if !data.is_empty() {
            spi::transmit(self.device, true, data)?;
        }
        Ok(())
    }
    fn reset(&self, full: bool) -> Status {
        level(WS154_EPD_RST, false)?;
        delay(if full { 20 } else { 10 });
        level(WS154_EPD_RST, true)?;
        delay(if full { 50 } else { 10 });
        if full {
            self.write(0x12, &[])?;
            delay(10);
        }
        Ok(())
    }
    fn open(&mut self) -> Status {
        // Set the inactive latch before enabling the supply GPIO output.
        level(WS154_EPD_PWR, true)?;
        direction(WS154_EPD_PWR, GPIO_MODE_OUTPUT)?;
        level(WS154_EPD_PWR, false)?;
        self.panel_on = true;
        delay(10);
        direction(WS154_EPD_RST, GPIO_MODE_OUTPUT)?;
        direction(WS154_EPD_DC, GPIO_MODE_OUTPUT)?;
        direction(WS154_EPD_BUSY, GPIO_MODE_INPUT)?;
        spi::initialize()?;
        self.bus_open = true;
        spi::add(&mut self.device)?;
        level(WS154_EPD_RST, true)?;
        delay(50);
        self.reset(true)?;
        idle(10_000)
    }
    fn activate(&mut self) -> Status {
        self.write(0x20, &[])?;
        // BUSY may rise late. Require a pulse before waiting for completion.
        let deadline = spi::now() + 1_000_000;
        while !spi::busy() {
            if spi::now() >= deadline {
                spi::error(
                    c"No BUSY assertion after activation",
                    c"",
                    ESP_ERR_TIMEOUT as i32,
                );
                return Err(ESP_ERR_TIMEOUT as i32);
            }
            spi::tick();
        }
        idle(30_000)?;
        self.refreshed = true;
        Ok(())
    }
    fn frame(&self, cmd: u8, bytes: &[u8]) -> Status {
        self.write(0x4e, &[0])?;
        self.write(0x4f, &[151, 0])?;
        self.write(cmd, bytes)
    }
    fn configure(&self, full: bool) -> Status {
        if !full || self.refreshed {
            self.reset(full)?;
        }
        if full {
            self.write(0x01, &[151, 0, 0])?;
            self.write(0x11, &[1])?;
        } else {
            self.write(0x3c, &[0x80])?;
        }
        // Descending Y, starting at RAM row 151 as in the vendor sample.
        self.write(0x44, &[0, 24])?;
        self.write(0x45, &[151, 0, 0, 0])?;
        if full {
            self.write(0x3c, &[5])?;
            self.write(0x18, &[0x80])?;
        }
        Ok(())
    }
    fn refresh(&mut self, bytes: &[u8], Refresh { full, seed }: Refresh) -> Status {
        self.configure(full)?;
        self.frame(0x24, bytes)?;
        if full && seed {
            self.frame(0x26, bytes)?;
        }
        self.write(0x22, &[if full { 0xf7 } else { 0xff }])?;
        self.activate()
    }
    fn close(&mut self, success: bool) -> i32 {
        let mut result = 0;
        let mut record = |status: Status, op: &CStr| {
            if let Err(err) = status {
                spi::error(c"%s failed: %s", op, err);
                if result == 0 {
                    result = err;
                }
            }
        };
        if !self.device.is_null() {
            if success {
                record(self.write(0x10, &[1]), c"Panel sleep");
                delay(100);
            }
            record(spi::remove(self.device), c"SPI device removal");
            self.device = ptr::null_mut();
        }
        if self.bus_open {
            record(spi::release(), c"SPI bus release");
            self.bus_open = false;
        }
        if self.panel_on {
            for pin in [
                WS154_EPD_RST,
                WS154_EPD_DC,
                WS154_EPD_CS,
                WS154_EPD_CLK,
                WS154_EPD_MOSI,
            ] {
                record(direction(pin, GPIO_MODE_INPUT), c"Signal isolation");
            }
        }
        // Supply cutoff must also run after failed startup or failed signal isolation.
        let cutoff = level(WS154_EPD_PWR, true);
        record(cutoff, c"Panel power cutoff");
        if cutoff.is_ok() {
            self.panel_on = false;
        }
        self.refreshed = false;
        result
    }
}
/// # Safety
/// One task exclusively owns the panel through close, including on failure.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gdem_panel_open() -> i32 {
    // SAFETY: The caller is the sole panel owner and no previous operation retains the global borrow.
    unsafe { (&mut *(&raw mut PANEL)).open().err().unwrap_or(0) }
}
/// # Safety
/// The sole owner must provide a readable frame of GDEM_FRAME_BYTES bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gdem_panel_refresh(frame: *const u8, full: bool, seed: bool) -> i32 {
    // SAFETY: The owner provides a full readable frame separate from the transport state.
    let bytes = unsafe { core::slice::from_raw_parts(frame, GDEM_FRAME_BYTES) };
    // SAFETY: The single owner holds the panel exclusively until the synchronous transfer returns.
    unsafe {
        (&mut *(&raw mut PANEL))
            .refresh(bytes, Refresh { full, seed })
            .err()
            .unwrap_or(0)
    }
}
/// # Safety
/// Must be called by the sole panel owner after each attempted open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gdem_panel_close(success: bool) -> i32 {
    // SAFETY: The owner has finished all transfers before borrowing the panel for power down.
    unsafe { (&mut *(&raw mut PANEL)).close(success) }
}
