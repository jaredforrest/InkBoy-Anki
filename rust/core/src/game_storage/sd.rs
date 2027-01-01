//! The application task owns the card from mount until USB handoff.
use super::{INVALID_SIZE, NOT_FOUND, OK, c_char, c_void, ptr};
use crate::target_abi::{
    posix::{Mode, Offset},
    sdk::{
        FAT_ALIGN, FAT_SIZE, FAT_max_files, S_IFMT, S_IFREG, SD_FLAGS, SDMMC_CURRENT_LIMIT_200MA,
        SDMMC_DELAY_PHASE_0, SDMMC_DRIVER_STRENGTH_B, SDMMC_FREQ_DEFAULT, SDMMC_HOST_SLOT_1,
        STAT_ALIGN, STAT_SIZE, STAT_st_mode, STAT_st_size, WS154_SD_CLK, WS154_SD_CMD, WS154_SD_D0,
    },
};
use core::sync::atomic::{AtomicPtr, Ordering};
mod host;
use host::Host;

static CARD: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
const ROOT: *const c_char = c"/sdcard".as_ptr();

// ESP32-S3 defaults for unused signals. The WS154 connects only D0.
#[repr(C)]
struct Slot {
    clk: i32,
    cmd: i32,
    d0: i32,
    d1: i32,
    d2: i32,
    d3: i32,
    d4: i32,
    d5: i32,
    d6: i32,
    d7: i32,
    cd: i32,
    wp: i32,
    width: u8,
    flags: u32,
}
crate::target_abi::layout!(Slot,SLOT_SIZE,SLOT_ALIGN,
clk=>SLOT_clk,
cmd=>SLOT_cmd,
d0=>SLOT_d0,
d1=>SLOT_d1,
d2=>SLOT_d2,
d3=>SLOT_d3,
d4=>SLOT_d4,
d5=>SLOT_d5,
d6=>SLOT_d6,
d7=>SLOT_d7,
cd=>SLOT_cd,
wp=>SLOT_wp,
width=>SLOT_width,
flags=>SLOT_flags,
);

const SLOT: Slot = Slot {
    clk: WS154_SD_CLK as i32,
    cmd: WS154_SD_CMD as i32,
    d0: WS154_SD_D0 as i32,
    d1: 4,
    d2: 12,
    d3: 13,
    d4: 33,
    d5: 34,
    d6: 35,
    d7: 36,
    cd: -1,
    wp: -1,
    width: 1,
    flags: 0,
};

// Zero every optional flag, especially format_if_mount_failed.
#[repr(C, align(4))]
struct MountConfig([u8; FAT_SIZE]);
#[repr(C, align(8))]
struct Stat([u8; STAT_SIZE]);
const _: () = {
    assert!(FAT_ALIGN == align_of::<MountConfig>());
    assert!(FAT_max_files + size_of::<i32>() <= FAT_SIZE);
    assert!(STAT_ALIGN == align_of::<Stat>());
    assert!(STAT_st_mode + size_of::<Mode>() <= STAT_SIZE);
    assert!(STAT_st_size + size_of::<Offset>() <= STAT_SIZE);
};
unsafe extern "C" {
    fn esp_vfs_fat_sdmmc_mount(
        root: *const c_char,
        host: *const Host,
        slot: *const Slot,
        config: *const MountConfig,
        card: *mut *mut c_void,
    ) -> i32;
    fn esp_vfs_fat_sdcard_unmount(root: *const c_char, card: *mut c_void) -> i32;
    fn stat(path: *const c_char, info: *mut Stat) -> i32;
}

#[unsafe(no_mangle)]
extern "C" fn game_storage_root() -> *const c_char {
    ROOT
}

#[unsafe(no_mangle)]
extern "C" fn inkboy_storage_mounted() -> bool {
    !CARD.load(Ordering::Acquire).is_null()
}

#[unsafe(no_mangle)]
extern "C" fn game_storage_mount() -> i32 {
    if inkboy_storage_mounted() {
        return OK;
    }
    let mut config = MountConfig([0; FAT_SIZE]);
    config.0[FAT_max_files..FAT_max_files + 4].copy_from_slice(&3i32.to_ne_bytes());
    let mut card = ptr::null_mut();
    let result =
        // SAFETY: The probed host, slot and config layouts match IDF and card is a writable handle slot.
        unsafe { esp_vfs_fat_sdmmc_mount(ROOT, &host::defaults(), &SLOT, &config, &mut card) };
    if result == OK {
        CARD.store(card, Ordering::Release)
    }
    result
}

#[unsafe(no_mangle)]
extern "C" fn game_storage_close() -> i32 {
    let card = CARD.load(Ordering::Acquire);
    if card.is_null() {
        return OK;
    }
    // SAFETY: The app serializes unmount and owns the handle returned for this same root.
    let result = unsafe { esp_vfs_fat_sdcard_unmount(ROOT, card) };
    if result == OK {
        CARD.store(ptr::null_mut(), Ordering::Release)
    }
    result
}

#[unsafe(no_mangle)]
unsafe extern "C" fn inkboy_storage_file_info(path: *const c_char, size: *mut usize) -> i32 {
    let mut info = Stat([0; STAT_SIZE]);
    // SAFETY: The caller supplies a terminated path and Stat has the probed size and alignment.
    if unsafe { stat(path, &mut info) } != 0 {
        return NOT_FOUND;
    }
    let mut mode_bytes = [0; size_of::<Mode>()];
    mode_bytes.copy_from_slice(&info.0[STAT_st_mode..STAT_st_mode + size_of::<Mode>()]);
    let mode = Mode::from_ne_bytes(mode_bytes);
    let mut size_bytes = [0; size_of::<Offset>()];
    size_bytes.copy_from_slice(&info.0[STAT_st_size..STAT_st_size + size_of::<Offset>()]);
    let bytes = Offset::from_ne_bytes(size_bytes);
    if mode as usize & S_IFMT != S_IFREG || bytes < 0 {
        return INVALID_SIZE;
    }
    // SAFETY: The ABI requires one writable size output on success.
    unsafe { size.write(bytes as usize) };
    OK
}

// USB owns the raw card throughout a dedicated boot. Never mount the app VFS here.
#[unsafe(no_mangle)]
unsafe extern "C" fn inkboy_sd_init_raw(card: *mut c_void) -> i32 {
    unsafe extern "C" {
        fn sdmmc_host_init() -> i32;
        fn sdmmc_host_init_slot(slot: i32, config: *const Slot) -> i32;
        fn sdmmc_card_init(host: *const Host, card: *mut c_void) -> i32;
        fn sdmmc_host_deinit() -> i32;
    }
    let host = host::defaults();
    // SAFETY: USB boot exclusively owns the host and supplies aligned storage for the SDK card.
    unsafe {
        let mut err = sdmmc_host_init();
        if err != OK {
            return err;
        }
        err = sdmmc_host_init_slot(SDMMC_HOST_SLOT_1 as i32, &SLOT);
        if err == OK {
            err = sdmmc_card_init(&host, card);
        }
        if err != OK {
            sdmmc_host_deinit();
        }
        err
    }
}
