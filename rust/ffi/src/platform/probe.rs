//! USB-only GDEM game and calibration probe. No card or controller required.
use super::sdk;
use core::{ffi::{c_char, c_void}, mem::MaybeUninit, ptr};
use inkboy_core::{
    fast_display::{
        fast_display_finish, fast_display_full, fast_display_gray_last_scans, fast_display_pending,
        fast_display_set_gray_adaptive, fast_display_set_gray_config, fast_display_set_gray_game,
        fast_display_set_gray_holds, fast_display_set_gray_immediate,
        fast_display_set_gray_strength, fast_display_update, fast_display_wait_slot,
    },
    frame::{
        LatestFrame, PACKED_BYTES, latest_frame_acquire, latest_frame_publish, latest_frame_seed,
    },
    gray_plan::{Adaptive, Config},
};
mod bindings;
use bindings::{
    _binary_probe_rom_end, _binary_probe_rom_start, Buffers, Handle, esp_log_level_set,
    esp_timer_get_time, gb_emulator_frame, gb_emulator_init, gb_emulator_pixels,
    gb_video_convert_fast, gb_video_prepare_gray, gpio_deep_sleep_hold_dis, gpio_hold_dis,
    screen_draw_gray_motion_labels, screen_draw_hud, screen_packed_image, screen_panel,
    screen_video, ssd1681_create, ssd1681_destroy, ssd1681_enable_continuous_play,
    ssd1681_gdem0189t61_vcom, ssd1681_power_on, usb_serial_jtag_driver_install,
    usb_serial_jtag_read_bytes, usb_serial_jtag_write_bytes, vTaskDelay, vTaskDelete,
    ws154_power_latch_on, xTaskCreatePinnedToCore,
};
mod display;
mod patterns;
mod settings;
use display::{Display, GRAY, Profile, Status, TIMEOUT, check, now};
mod calibration;
mod play;

static mut LATEST: MaybeUninit<LatestFrame> = MaybeUninit::uninit();
const SECOND: u32 = sdk::CONFIG_FREERTOS_HZ as u32;

fn say(text: &str) {
    // SAFETY: The synchronous serial write borrows exactly the bytes of text through its timeout.
    unsafe {
        usb_serial_jtag_write_bytes(text.as_ptr(), text.len(), SECOND);
    }
}
struct Serial;
impl core::fmt::Write for Serial {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        say(text);
        Ok(())
    }
}
fn report(args: core::fmt::Arguments<'_>) {
    use core::fmt::Write;
    let _ = Serial.write_fmt(args);
}
fn read(seconds: u32) -> Option<u8> {
    let mut byte = 0;
    // SAFETY: The driver receives one writable byte and only a complete read is returned.
    (unsafe { usb_serial_jtag_read_bytes(&mut byte, 1, seconds * SECOND) } == 1).then_some(byte)
}
fn line(buffer: &mut [u8], timeout: u32) -> Option<&[u8]> {
    let mut count = 0;
    while count < buffer.len() {
        let Some(byte) = read(timeout) else {
            // The original freeze command also accepts a complete line
            // terminated by the two-second serial timeout.
            return (timeout == 2).then_some(&buffer[..count]);
        };
        if matches!(byte, b'\r' | b'\n') {
            if count != 0 {
                break;
            }
        } else {
            buffer[count] = byte;
            count += 1;
        }
    }
    Some(&buffer[..count])
}

extern "C" fn emulate(_: *mut c_void) {
    let epoch = now();
    let mut n = 0u32;
    loop {
        n = n.wrapping_add(1);
        // SAFETY: Only this emulator task advances frames after initialization. Null deletion selects itself.
        unsafe {
            if !gb_emulator_frame(false) {
                say("\r\nEMULATOR FAILED\r\n");
                vTaskDelete(ptr::null_mut());
                return;
            }
            latest_frame_publish((&raw mut LATEST).cast(), gb_emulator_pixels());
            let wait = epoch + patterns::frame_time(n) - now();
            vTaskDelay(if wait > 1000 {
                ((wait / 1000) * i64::from(SECOND) / 1000) as u32
            } else {
                1
            });
        }
    }
}

struct Probe {
    started: bool,
    bars: bool,
    duration: i64,
    vcom: u8,
}
impl Probe {
    fn dispatch(&mut self, cmd: u8) {
        match cmd {
            b'b' => self.bars = true,
            b'l' => self.duration = 120_000_000,
            b'1'..=b'5' => {
                let code = super::darkness::VCOM[usize::from(cmd - b'1')];
                // SAFETY: The probe owner applies a bounded panel code between display runs.
                if unsafe { ssd1681_gdem0189t61_vcom(code) } {
                    self.vcom = cmd - b'0';
                }
            }
            b'c' | b'm' => calibration::command(cmd == b'm', self.vcom),
            b'w' | b'W' => calibration::whites(cmd == b'W'),
            b'd' | b'g' | b's' | b't' | b'u' | b'v' | b'f' => self.run(cmd),
            _ => {}
        }
    }
    fn run(&mut self, cmd: u8) {
        let freeze = if cmd == b'f' {
            let mut buffer = [0; 80];
            let Some(value) = line(&mut buffer, 2).and_then(settings::Freeze::parse) else {
                say("\r\nCAL_INVALID\r\n");
                return;
            };
            Some(value)
        } else {
            None
        };
        let motion = matches!(cmd, b't' | b'u' | b'v' | b'f');
        if !motion && !self.started {
            // SAFETY: The pinned emulator entry ignores its null argument and needs no returned handle.
            self.started = unsafe {
                xTaskCreatePinnedToCore(
                    emulate,
                    c"gb_player".as_ptr(),
                    8192,
                    ptr::null_mut(),
                    4,
                    ptr::null_mut(),
                    1,
                )
            } == 1;
        }
        let mode = match cmd {
            b'd' => 0,
            b's' => 2,
            _ => GRAY,
        };
        self.play(mode, if motion { cmd } else { 0 }, freeze);
    }
}

#[unsafe(no_mangle)]
extern "C" fn app_main() {
    // SAFETY: The unique probe entry owns startup. The linker bounds the ROM and frame seeding precedes playback.
    unsafe {
        if ws154_power_latch_on(sdk::WS154_BATTERY_LATCH as i32) != 0 {
            return;
        }
        gpio_deep_sleep_hold_dis();
        gpio_hold_dis(sdk::WS154_EPD_PWR as i32);
        if usb_serial_jtag_driver_install(&Buffers { tx: 256, rx: 256 }) != 0 {
            return;
        }
        esp_log_level_set(c"*".as_ptr(), 2);
        let rom = &raw const _binary_probe_rom_start;
        let size = (&raw const _binary_probe_rom_end).addr() - rom.addr();
        if !gb_emulator_init(rom, size) {
            say("\r\nROM REJECTED\r\n");
            return;
        }
        latest_frame_seed((&raw mut LATEST).cast(), gb_emulator_pixels());
    }
    let mut probe = Probe {
        started: false,
        bars: false,
        duration: 20_000_000,
        vcom: 4,
    };
    loop {
        say("\r\nPROBE READY\r\n");
        let command = loop {
            if let Some(c) = read(1) {
                break c;
            }
        };
        probe.dispatch(command);
    }
}
