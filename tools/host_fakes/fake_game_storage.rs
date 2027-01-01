//! In-memory card. All transfer functions run outside the emulator lock.
use inkboy_core::game_transfer::SaveBuffer;
use std::{ffi::c_char, ptr};
#[path = "fake_game_storage/checkpoints.rs"]
mod checkpoints;
type Entry = [c_char; 256];
#[repr(C)]
pub struct Storage {
    pub(crate) root: [c_char; 256],
    pub(crate) mount_error: i32,
    pub(crate) read_error: i32,
    pub(crate) load_save_error: i32,
    pub(crate) save_error: i32,
    pub(crate) save_state_error: i32,
    pub(crate) load_state_error: i32,
    pub(crate) has_state_error: i32,
    pub(crate) list_error: i32,
    pub(crate) close_error: i32,
    pub(crate) rom_size: usize,
    pub(crate) list_count: usize,
    pub(crate) save_fill: u8,
    pub(crate) disk_save: [u8; 8192],
    pub(crate) disk_state: [u8; 16],
    pub(crate) disk_save_size: usize,
    pub(crate) has_state: bool,
    pub(crate) slots: [[u8; 16]; 3],
    pub(crate) has_slot: [bool; 3],
    pub(crate) save_slot_error: i32,
    pub(crate) load_slot_error: i32,
    pub(crate) has_slot_error: i32,
    pub(crate) slot_writes: u32,
    pub(crate) slot_reads: u32,
    pub(crate) listed: [Entry; 64],
    pub(crate) save_writes: u32,
    pub(crate) state_writes: u32,
    pub(crate) state_reads: u32,
}
// SAFETY: All fields are integer, bool, or arrays thereof, so zero represents an empty card.
const EMPTY: Storage = unsafe { std::mem::zeroed() };
#[unsafe(no_mangle)]
pub static mut fake_storage: Storage = EMPTY;
unsafe extern "C" {
    static mut host_mutexes_held: u32;
    fn host_trace(format: *const c_char, ...);
    fn calloc(count: usize, size: usize) -> *mut u8;
    fn snprintf(dst: *mut c_char, size: usize, format: *const c_char, ...) -> i32;
}
fn unlocked() {
    // SAFETY: The single scenario thread updates this host lock counter synchronously.
    assert_eq!(unsafe { host_mutexes_held }, 0);
}
#[unsafe(no_mangle)]
pub extern "C" fn fake_storage_reset() {
    // SAFETY: Reset runs before transfers on the sole thread with no borrowed card buffers.
    unsafe {
        fake_storage = Storage {
            rom_size: 32768,
            ..EMPTY
        };
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn game_storage_mount() -> i32 {
    // SAFETY: The mount result is set by this same thread before the call.
    unsafe { fake_storage.mount_error }
}
#[unsafe(no_mangle)]
pub extern "C" fn game_storage_root() -> *const c_char {
    // SAFETY: The root array resides in the process-lifetime simulated card.
    unsafe { (&raw const fake_storage.root).cast() }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_video_path(entry: *const Entry, path: *mut c_char) -> bool {
    // SAFETY: Both input names are terminated, and the video ABI supplies a 288-byte path buffer.
    let n = unsafe {
        snprintf(
            path,
            288,
            c"%s/%s.video".as_ptr(),
            game_storage_root(),
            entry.cast::<c_char>(),
        )
    };
    game_storage_mount() == 0 && (1..288).contains(&n)
}
#[unsafe(no_mangle)]
pub extern "C" fn game_storage_close() -> i32 {
    // SAFETY: The literal needs no variadic arguments, and this thread owns the close result.
    unsafe {
        host_trace(c"game_storage_close".as_ptr());
        fake_storage.close_error
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_list(
    entries: *mut Entry,
    capacity: usize,
    count: *mut usize,
    truncated: *mut bool,
) -> i32 {
    unlocked();
    // SAFETY: The two output slots and capacity entries are writable and distinct from the card list.
    unsafe {
        let n = fake_storage.list_count;
        assert!(n <= capacity && n <= 64);
        *count = n;
        *truncated = false;
        if n > 0 {
            ptr::copy_nonoverlapping((&raw const fake_storage.listed).cast(), entries, n);
        }
        fake_storage.list_error
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_read(
    _: *const Entry,
    rom: *mut *mut u8,
    size: *mut usize,
) -> i32 {
    unlocked();
    // SAFETY: The caller owns both output slots and receives the fresh allocation after the null check.
    unsafe {
        if fake_storage.read_error != 0 {
            return fake_storage.read_error;
        }
        *size = fake_storage.rom_size;
        *rom = calloc(1, *size);
        assert!(!(*rom).is_null());
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_read_battery(
    _: *const Entry,
    _: *const u8,
    _: usize,
    output: SaveBuffer,
) -> i32 {
    unlocked();
    let SaveBuffer {
        data,
        capacity,
        loaded,
    } = output;
    // SAFETY: The save buffer covers capacity bytes and loaded is a distinct writable size.
    unsafe {
        if capacity != 0 {
            ptr::write_bytes(data, fake_storage.save_fill, capacity);
        }
        *loaded = capacity;
        fake_storage.load_save_error
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_save(_: *const Entry, data: *const u8, size: usize) -> i32 {
    unlocked();
    assert!(size <= 8192);
    // SAFETY: The input is distinct from the bounded 8192-byte disk save.
    unsafe {
        fake_storage.save_writes += 1;
        if fake_storage.save_error != 0 {
            return fake_storage.save_error;
        }
        if size != 0 {
            ptr::copy_nonoverlapping(data, (&raw mut fake_storage.disk_save).cast(), size);
        }
        fake_storage.disk_save_size = size;
    }
    0
}
// The historical fake uses a short rolling checksum, not a production CRC.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_crc32(data: *const u8, size: usize) -> u32 {
    let mut crc = size as u32;
    for i in 0..size {
        // SAFETY: The caller supplies size readable save bytes and the loop stays within that range.
        crc = crc.wrapping_mul(33) ^ u32::from(unsafe { *data.add(i) });
    }
    crc
}
