//! The host harness supplies a per-run directory. Exercise real catalog,
//! battery and checkpoint codecs with deterministic emulator acceptance.
use inkboy_core::game_transfer::{RomIdentity, SaveBuffer};
use inkboy_core::{game_selection::GameEntry, game_storage::*};
use std::{
    ffi::{CStr, c_char, c_void},
    fs,
    path::{Path, PathBuf},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

static MOUNTED: AtomicBool = AtomicBool::new(false);
unsafe extern "C" {
    static mut host_heap_fail_all: bool;
    fn heap_caps_free(data: *mut c_void);
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_storage_mounted() -> bool {
    MOUNTED.load(Ordering::Relaxed)
}
#[unsafe(no_mangle)]
extern "C" fn game_storage_mount() -> i32 {
    MOUNTED.store(true, Ordering::Relaxed);
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn inkboy_storage_file_info(path: *const c_char, size: *mut usize) -> i32 {
    // SAFETY: The host stat shim receives a terminated path valid until the query returns.
    let path = unsafe { CStr::from_ptr(path) }.to_str().unwrap();
    let Ok(meta) = fs::metadata(path) else {
        return 0x105;
    };
    if !meta.is_file() {
        return 0x104;
    }
    // SAFETY: The ABI supplies a writable size slot separate from the host metadata.
    unsafe { size.write(meta.len() as usize) };
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gb_emulator_validate_rom(rom: *const u8, size: usize) -> bool {
    // SAFETY: On the accepted size path the validator receives an initialized ROM allocation.
    size == 32768 && unsafe { rom.read() } == 42
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gb_emulator_rom_save_accepted(
    rom: *const u8,
    size: usize,
    save_size: usize,
) -> bool {
    // SAFETY: Forward the caller's ROM pointer and byte count unchanged to the validator.
    save_size == 8 && unsafe { gb_emulator_validate_rom(rom, size) }
}
#[unsafe(no_mangle)]
extern "C" fn esp_log_write(_: i32, _: *const c_char, _: *const c_char) {}

fn battery(entry: &GameEntry, root: &Path, rom: *mut u8, size: usize) {
    let old = [1; 8];
    let latest = [2; 8];
    let mut data = [0; 8];
    let mut loaded = 0;
    // SAFETY: Each save read borrows a distinct eight-byte buffer and length output.
    unsafe {
        let read = |data: &mut [u8; 8], loaded: &mut usize| {
            game_storage_read_battery(
                entry,
                rom,
                size,
                SaveBuffer {
                    data: data.as_mut_ptr(),
                    capacity: 8,
                    loaded,
                },
            )
        };
        assert_eq!(read(&mut data, &mut loaded), 0x105);
        assert_eq!(game_storage_save(entry, old.as_ptr(), 8), 0);
        assert_eq!(game_storage_save(entry, latest.as_ptr(), 8), 0);
        assert_eq!(read(&mut data, &mut loaded), 0);
        assert_eq!((loaded, data), (8, latest));
        fs::write(root.join("example.sav"), [2]).unwrap();
        assert_eq!(read(&mut data, &mut loaded), 0);
        assert_eq!((loaded, data), (8, old));
    }
}

fn checkpoints(entry: &GameEntry, rom: *mut u8, size: usize) {
    let old = [1; 8];
    let latest = [2; 8];
    let mut data = [0; 8];
    let mut exists = true;
    // SAFETY: The live ROM and entry remain valid through the checksum and state transfers.
    unsafe {
        let crc = game_storage_crc32(rom.cast(), size);
        let size = u32::try_from(size).unwrap();
        assert_eq!(game_storage_has_state(entry, crc, size, 8, &mut exists), 0);
        assert!(!exists);
        assert_eq!(
            game_storage_save_state(entry, crc, size, old.as_ptr(), 8),
            0
        );
        assert_eq!(game_storage_has_state(entry, crc, size, 8, &mut exists), 0);
        assert!(exists);
        assert_eq!(
            game_storage_load_state(entry, crc, size, data.as_mut_ptr(), 8),
            0
        );
        assert_eq!(data, old);
        let identity = RomIdentity {
            crc,
            rom_size: size,
        };
        assert_eq!(
            game_storage_write_checkpoint(entry, 2, identity, latest.as_ptr(), 8),
            0
        );
        assert_eq!(
            game_storage_read_checkpoint(entry, 2, identity, data.as_mut_ptr(), 8),
            0
        );
        assert_eq!(data, latest);
        assert_eq!(
            game_storage_read_checkpoint(
                entry,
                2,
                RomIdentity {
                    crc: crc.wrapping_add(1),
                    rom_size: size
                },
                data.as_mut_ptr(),
                8
            ),
            0x106
        );
        assert_eq!(
            game_storage_read_checkpoint(entry, 2, identity, data.as_mut_ptr(), 7),
            0x104
        );
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let root = PathBuf::from(std::env::var_os("HOST_TEST_DIR").unwrap());
    let mut video = [0; 288];
    let mut count = 0;
    let mut truncated = false;
    let mut expected = [0u8; 32768];
    expected[0] = 42;
    let mut rom = ptr::null_mut();
    let mut size = 0;
    // SAFETY: Entries are byte arrays. The local output slots and 288-byte path remain live throughout.
    unsafe {
        let mut entries: [GameEntry; 2] = std::mem::zeroed();
        assert!(!game_storage_video_path(
            ptr::from_ref(&entries[0]).cast(),
            video.as_mut_ptr()
        ));
        fs::write(root.join("example.gb"), expected).unwrap();
        assert_eq!(
            game_storage_list(entries.as_mut_ptr(), 2, &mut count, &mut truncated),
            0
        );
        assert_eq!((count, truncated), (1, false));
        let entry = &entries[0];
        assert_eq!(CStr::from_ptr(ptr::from_ref(entry).cast()), c"example.gb");
        assert!(game_storage_video_path(
            ptr::from_ref(entry).cast(),
            video.as_mut_ptr()
        ));
        assert_eq!(
            CStr::from_ptr(video.as_ptr()).to_str().unwrap(),
            root.join("example.gb.video").to_str().unwrap()
        );
        host_heap_fail_all = true;
        assert_eq!(game_storage_read(entry, &mut rom, &mut size), 0x101);
        assert!(rom.is_null() && size == 0);
        host_heap_fail_all = false;
        assert_eq!(game_storage_read(entry, &mut rom, &mut size), 0);
        assert_eq!(size, expected.len());
        assert_eq!(std::slice::from_raw_parts(rom, size), expected);
        battery(entry, &root, rom, size);
        checkpoints(entry, rom, size);
        heap_caps_free(rom.cast());
    }
    0
}
