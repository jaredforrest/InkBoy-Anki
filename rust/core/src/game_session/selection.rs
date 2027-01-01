use super::{
    CORE, CRC, CURRENT, DIRTY, EMULATED, GAMES, GameEntry, GameVideo, PSRAM, READY, ROM, SIZE,
    SeqCst, c_char, display_config_set_game_video, game_session_name, game_session_ready,
    game_session_slot_exists, game_storage_crc32, game_storage_has_state, game_video_load,
    gb_emulator_init, gb_emulator_save_load, gb_emulator_save_size, gb_emulator_shutdown,
    gb_emulator_state_copy, gb_emulator_state_load, gb_emulator_state_size, heap_caps_free,
    heap_caps_malloc, menu_notice, ptr, saves,
};
#[cfg(target_arch = "xtensa")]
use super::{esp_ptr_external_ram, gb_emulator_pixels};
use crate::game_transfer::Cartridge;
use crate::{
    game_checkpoints::{game_session_ensure_saved, inkboy_game_load},
    game_selection::{SavedGame, choose_game_start, inkboy_select_game},
};

static mut SUSPENDED: *mut u8 = ptr::null_mut();
static mut SUSPENDED_SIZE: usize = 0;

unsafe fn release() {
    // SAFETY: The application owns the suspension allocation or null and clears it on release.
    unsafe {
        heap_caps_free(SUSPENDED.cast());
        SUSPENDED = ptr::null_mut();
        SUSPENDED_SIZE = 0;
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_suspend_for_anki() -> bool {
    if !game_session_ready() {
        return true;
    }
    if !game_session_ensure_saved() {
        return false;
    }
    // SAFETY: CORE excludes emulation while copying into newly allocated state-sized storage.
    let ok = CORE.with(|| unsafe {
        SUSPENDED_SIZE = gb_emulator_state_size();
        SUSPENDED = heap_caps_malloc(SUSPENDED_SIZE, PSRAM).cast();
        let copied = !SUSPENDED.is_null() && gb_emulator_state_copy(SUSPENDED, SUSPENDED_SIZE);
        if copied {
            gb_emulator_shutdown()
        }
        copied
    });
    if !ok {
        // SAFETY: Release the failed allocation before displaying the static terminated error strings.
        unsafe {
            release();
            menu_notice(
                c"MEMORY ERROR".as_ptr(),
                c"COULD NOT PAUSE GAME".as_ptr(),
                c"TRY AGAIN".as_ptr(),
            );
        }
    }
    ok
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_resume_after_anki() {
    // SAFETY: The paused session retains ROM and the copied state until restoration under CORE.
    unsafe {
        if SUSPENDED.is_null() {
            return;
        }
        let ok = CORE.with(|| {
            gb_emulator_init(ROM, SIZE) && gb_emulator_state_load(SUSPENDED, SUSPENDED_SIZE)
        });
        release();
        if !ok {
            READY.store(false, SeqCst);
            menu_notice(
                c"RESUME ERROR".as_ptr(),
                c"SAVED CHECKPOINT KEPT".as_ptr(),
                c"RESELECT GAME".as_ptr(),
            );
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn inkboy_install_cartridge(
    entry: *const GameEntry,
    cartridge: Cartridge,
) -> bool {
    let Cartridge {
        rom,
        size,
        save,
        capacity,
        snapshot,
        have_save,
        loaded,
    } = cartridge;
    // SAFETY: The loader transfers disjoint buffers and a live entry after draining the previous writer.
    unsafe {
        let ok = CORE.with(|| {
            let init = gb_emulator_init(rom, size);
            #[cfg(target_arch = "xtensa")]
            if init {
                let location = if esp_ptr_external_ram(gb_emulator_pixels().cast()) {
                    c"external"
                } else {
                    c"internal"
                };
                log!(b'I', c"PLAYER_GRAPHICS,ram,%s", location.as_ptr());
            }
            EMULATED.store(0, SeqCst);
            init && gb_emulator_save_size() == capacity
                && (!have_save || gb_emulator_save_load(save, loaded))
        });
        heap_caps_free(ROM.cast());
        heap_caps_free(save.cast());
        ROM = rom;
        SIZE = size;
        CRC = game_storage_crc32(rom.cast(), size);
        saves::BATTERY = capacity;
        saves::configure(snapshot, capacity);
        CURRENT = entry.read();
        READY.store(ok, SeqCst);
        DIRTY.store(false, SeqCst);
        let mut video = GameVideo::default();
        game_video_load(entry.cast(), &mut video);
        display_config_set_game_video(&video);
        if ok {
            log!(
                b'I',
                c"PLAYER_READY,game,%s,rom_bytes,%zu,save_bytes,%zu",
                game_session_name(),
                size,
                capacity
            )
        }
        ok
    }
}

extern "C" fn cancel() {
    READY.store(false, SeqCst);
    DIRTY.store(false, SeqCst)
}
pub(super) extern "C" fn choose() -> bool {
    // SAFETY: The loaded session is stable while probing state and slots with local output flags.
    unsafe {
        let mut resume = false;
        let mut slots = false;
        let error = game_storage_has_state(
            &raw const CURRENT,
            CRC,
            SIZE as u32,
            gb_emulator_state_size(),
            &mut resume,
        );
        for slot in 1..=3 {
            let mut present = false;
            // Keep even a damaged slot accessible for inspection.
            slots |= game_session_slot_exists(slot, &mut present) != 0 || present;
        }
        choose_game_start(
            game_session_name(),
            SavedGame {
                error: error != 0,
                resumable: resume,
                slots_present: slots,
            },
        )
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_select() -> bool {
    // SAFETY: The app exclusively owns all 64 menu entries and the callbacks consume selections synchronously.
    unsafe {
        inkboy_select_game(
            (&raw mut GAMES).cast(),
            game_session_name(),
            inkboy_game_load,
            choose,
            cancel,
        )
    }
}
