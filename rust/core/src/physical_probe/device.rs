//! Serial dispatcher linked only into explicitly requested physical-test builds.
#[cfg(not(feature = "physical-baseline"))]
use crate::target_abi::sdk::ENOENT;
#[cfg(not(feature = "physical-baseline"))]
use super::{LIVE, TEST};
use super::{CStr, Command, Line, destination, parse, transfer};
use crate::{
    display_config::{display_config_get, display_config_set},
    target_abi::sdk::{DISPLAY_DITHERED, MALLOC_CAP_8BIT, MALLOC_CAP_INTERNAL, MALLOC_CAP_SPIRAM},
};
use core::{
    ffi::{c_char, c_void},
    ptr,
};
type Text = *const c_char;
type Ptr = *mut c_void;
#[repr(C)]
struct Buffers {
    tx: u32,
    rx: u32,
}
crate::target_abi::layout!(Buffers,PROBE_JTAG_SIZE,PROBE_JTAG_ALIGN,
 tx=>PROBE_JTAG_tx_buffer_size,rx=>PROBE_JTAG_rx_buffer_size,
);
unsafe extern "C" {
    fn usb_serial_jtag_driver_install(config: *const Buffers) -> i32;
    fn usb_serial_jtag_read_bytes(data: *mut u8, len: u32, ticks: u32) -> i32;
    fn game_storage_mount() -> i32;
    fn game_session_physical_benchmark(rom: *const u8, size: usize, duration: u32) -> bool;
    static _binary_big2small_gb_start: u8;
    static _binary_big2small_gb_end: u8;
    fn heap_caps_get_free_size(caps: u32) -> usize;
    fn heap_caps_get_largest_free_block(caps: u32) -> usize;
    fn heap_caps_get_minimum_free_size(caps: u32) -> usize;
    fn uxTaskGetStackHighWaterMark(task: Ptr) -> u32;
    fn esp_log_write(level: i32, tag: Text, fmt: Text, ...);
    fn mkdir(path: Text, mode: u32) -> i32;
    fn fopen(path: Text, mode: Text) -> Ptr;
    fn fclose(file: Ptr) -> i32;
    fn fwrite(data: *const c_void, size: usize, count: usize, file: Ptr) -> usize;
    fn fflush(file: Ptr) -> i32;
    fn fileno(file: Ptr) -> i32;
    fn fsync(fd: i32) -> i32;
    fn unlink(path: Text) -> i32;
    fn rename(from: Text, to: Text) -> i32;
}

macro_rules! log {
    ($level:expr,$fmt:expr $(,$arg:expr)* $(,)?)=>{{
        #[allow(unused_unsafe)]
        unsafe {
            esp_log_write($level, c"physical-test".as_ptr(), $fmt.as_ptr() $(,$arg)*);
        }
    }}
}

#[cfg(not(feature = "physical-baseline"))]
mod review;

fn memory(phase: &CStr) {
    let internal = (MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT) as u32;
    let psram = MALLOC_CAP_SPIRAM as u32;
    log!(
        3,
        c"MEM %s internal=%u largest=%u min=%u psram=%u largest_psram=%u min_psram=%u stack=%u\n",
        phase.as_ptr(),
        heap_caps_get_free_size(internal),
        heap_caps_get_largest_free_block(internal),
        heap_caps_get_minimum_free_size(internal),
        heap_caps_get_free_size(psram),
        heap_caps_get_largest_free_block(psram),
        heap_caps_get_minimum_free_size(psram),
        uxTaskGetStackHighWaterMark(ptr::null_mut())
    );
}
fn mount() -> bool {
    // SAFETY: The probe task serializes SD card access and checks mount success before file operations.
    if unsafe { game_storage_mount() } != 0 {
        log!(1, c"SD_MOUNT_FAILED\n");
        return false;
    }
    for dir in [
        c"/sdcard/inkboy-test",
        c"/sdcard/inkboy-test/fonts",
        c"/sdcard/inkboy/fonts",
    ] {
        // SAFETY: Each directory path is terminated and remains live for mkdir.
        unsafe {
            mkdir(dir.as_ptr(), 0o700);
        }
    }
    true
}

fn receive(name: &[u8], size: usize) {
    let mut path = [0; 128];
    let Some(dest) = destination(name, size, &mut path).filter(|_| mount()) else {
        log!(1, c"PUT_REJECTED\n");
        return;
    };
    let n = dest.to_bytes().len();
    let mut temporary = [0; 136];
    temporary[..n].copy_from_slice(dest.to_bytes());
    temporary[n..n + 4].copy_from_slice(b".tmp");
    let tmp = temporary.as_ptr().cast();
    // SAFETY: The temporary path is terminated. The file stays open through all bounded transfer callbacks.
    unsafe {
        let file = fopen(tmp, c"wb".as_ptr());
        if file.is_null() {
            log!(1, c"PUT_OPEN_FAILED\n");
            return;
        }
        log!(3, c"PUT_READY %u\n", size);
        let received = transfer(
            size,
            |buf| usb_serial_jtag_read_bytes(buf.as_mut_ptr(), buf.len() as u32, 5000),
            |data| fwrite(data.as_ptr().cast(), 1, data.len(), file),
        );
        let mut ok = received == size && fflush(file) == 0 && fsync(fileno(file)) == 0;
        ok &= fclose(file) == 0;
        if ok {
            unlink(dest.as_ptr());
            ok = rename(tmp, dest.as_ptr()) == 0;
        } else {
            unlink(tmp);
        }
        let mut label = [0; 64];
        label[..name.len()].copy_from_slice(name);
        log!(
            3,
            c"PUT_DONE %s %u %d\n",
            label.as_ptr(),
            received,
            i32::from(ok)
        );
    }
}
fn benchmark(dither: bool) {
    let prior = display_config_get();
    if dither {
        let mut test = prior;
        test.mode = DISPLAY_DITHERED as u32;
        // SAFETY: The benchmark owns display configuration while the driver copies these test settings.
        unsafe { display_config_set(&test) }
    }
    memory(c"before_game");
    let start = &raw const _binary_big2small_gb_start;
    let size = (&raw const _binary_big2small_gb_end)
        .addr()
        .saturating_sub(start.addr());
    // SAFETY: The ROM linker symbols bound the immutable image for the duration of the benchmark.
    let ok = size > 0 && unsafe { game_session_physical_benchmark(start, size, 17) };
    log!(3, c"GAME_TEST_FINISHED %d\n", i32::from(ok));
    memory(c"after_game");
    // SAFETY: The display owner restores the saved copy before returning from the benchmark.
    unsafe { display_config_set(&prior) }
}

fn dispatch(cmd: Command<'_>) {
    match cmd {
        Command::Mount => log!(3, c"MOUNT %d\n", i32::from(mount())),
        Command::Memory => memory(c"manual"),
        Command::Put(name, size) => receive(name, size),
        Command::Benchmark(dither) => benchmark(dither),
        #[cfg(not(feature = "physical-baseline"))]
        Command::Local => review::local(),
        #[cfg(not(feature = "physical-baseline"))]
        Command::Live => review::live::run(),
        #[cfg(not(feature = "physical-baseline"))]
        Command::Cleanup => review::cleanup(),
    }
}
#[unsafe(no_mangle)]
extern "C" fn hardware_probe_run() {
    // SAFETY: The SDK copies the local USB buffer sizes during synchronous installation.
    let error = unsafe { usb_serial_jtag_driver_install(&Buffers { tx: 1024, rx: 2048 }) };
    log!(3, c"PROBE_READY %d\n", error);
    memory(c"home");
    let mut line = Line::new();
    loop {
        let mut byte = 0;
        // SAFETY: The read is limited to the single writable byte retained until the driver returns.
        if unsafe { usb_serial_jtag_read_bytes(&mut byte, 1, 100) } > 0 {
            if let Some(command) = line.push(byte).and_then(parse) {
                dispatch(command)
            }
        }
    }
}
