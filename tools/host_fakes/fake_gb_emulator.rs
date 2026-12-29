//! Single-threaded fake for one isolated host regression process.
use std::ptr;
unsafe extern "C" {
    static mut host_mutexes_held: u32;
}

#[repr(C)]
pub struct Emulator {
    pub(crate) pixels: [u8; 5760],
    pub(crate) live_save: [u8; 8192],
    pub(crate) live_state: [u8; 16],
    pub(crate) rom_save_size: usize,
    pub(crate) save_size: usize,
    pub(crate) state_size: usize,
    pub(crate) last_rom_size: usize,
    pub(crate) init_ok: bool,
    pub(crate) save_dirty: bool,
    pub(crate) save_copy_fails: bool,
    pub(crate) state_copy_fails: bool,
    pub(crate) state_load_fails: bool,
    pub(crate) init_calls: u32,
}
#[repr(C)]
#[derive(Default)]
pub struct Diagnostics {
    error: i32,
    error_argument: u16,
    error_pc: u16,
    ignored_io_reads: u32,
    ignored_io_writes: u32,
    first_ignored_io_address: u16,
    first_ignored_io_pc: u16,
}
const EMPTY: Emulator = unsafe { std::mem::zeroed() };

#[unsafe(no_mangle)]
pub static mut fake_gb: Emulator = EMPTY;
#[unsafe(no_mangle)]
pub extern "C" fn fake_gb_reset() {
    unsafe {
        fake_gb = Emulator {
            init_ok: true,
            state_size: 1,
            ..EMPTY
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_validate_rom(_: *const u8, _: usize) -> bool {
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_rom_save_size(_: *const u8, size: usize) -> usize {
    unsafe {
        fake_gb.last_rom_size = size;
        fake_gb.rom_save_size
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_init(_: *const u8, size: usize) -> bool {
    unsafe {
        fake_gb.init_calls += 1;
        fake_gb.last_rom_size = size;
        fake_gb.init_ok
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_frame(_: bool) -> bool {
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_pixels() -> *const u8 {
    unsafe { (&raw const fake_gb.pixels).cast() }
}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_buttons(_: u8) {}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_error() -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_diagnostics() -> Diagnostics {
    Diagnostics::default()
}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_shutdown() {}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_save_dirty() -> bool {
    unsafe { fake_gb.save_dirty }
}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_save_clean() {
    unsafe { fake_gb.save_dirty = false }
}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_audio_samples(_: *mut i16, _: usize) -> usize {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_save_size() -> usize {
    unsafe { fake_gb.save_size }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gb_emulator_save_copy(buffer: *mut u8, size: usize) -> bool {
    unsafe {
        assert!(host_mutexes_held != 0 && size == fake_gb.save_size && size <= 8192);
        if fake_gb.save_copy_fails {
            return false;
        }
        ptr::copy_nonoverlapping((&raw const fake_gb.live_save).cast(), buffer, size);
    }
    true
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gb_emulator_save_load(buffer: *const u8, size: usize) -> bool {
    unsafe {
        assert!(host_mutexes_held != 0 && size == fake_gb.save_size && size <= 8192);
        ptr::copy_nonoverlapping(buffer, (&raw mut fake_gb.live_save).cast(), size);
    }
    true
}
#[unsafe(no_mangle)]
pub extern "C" fn gb_emulator_state_size() -> usize {
    unsafe { fake_gb.state_size }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gb_emulator_state_copy(buffer: *mut u8, size: usize) -> bool {
    unsafe {
        assert!(host_mutexes_held != 0 && size == fake_gb.state_size && size <= 16);
        if fake_gb.state_copy_fails {
            return false;
        }
        ptr::copy_nonoverlapping((&raw const fake_gb.live_state).cast(), buffer, size);
    }
    true
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gb_emulator_state_load(buffer: *const u8, size: usize) -> bool {
    unsafe {
        assert!(host_mutexes_held != 0 && size == fake_gb.state_size && size <= 16);
        if fake_gb.state_load_fails {
            return false;
        }
        ptr::copy_nonoverlapping(buffer, (&raw mut fake_gb.live_state).cast(), size);
    }
    true
}
