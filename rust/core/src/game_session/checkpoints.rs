//! The application owns the paused core and drains the battery writer before
//! loading a manual slot. Never hold CORE across file access.
use super::{
    CORE, CRC, CURRENT, DIRTY, PSRAM, READY, SIZE, SeqCst, c_char, game_session_name,
    game_storage_has_checkpoint, game_storage_load_state, game_storage_read_checkpoint,
    game_storage_save_state, game_storage_write_checkpoint, gb_emulator_save_copy,
    gb_emulator_state_copy, gb_emulator_state_load, gb_emulator_state_size, heap_caps_free,
    heap_caps_malloc, saves,
};
use crate::game_transfer::RomIdentity;

#[unsafe(no_mangle)]
pub extern "C" fn inkboy_game_state_dirty() -> bool {
    DIRTY.load(SeqCst)
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_game_mark_dirty(value: bool) {
    DIRTY.store(value, SeqCst)
}

#[unsafe(no_mangle)]
extern "C" fn inkboy_game_write_state(slot: u32) -> i32 {
    // SAFETY: CORE copies into an exact-size allocation, which stays live until synchronous storage returns.
    unsafe {
        let size = gb_emulator_state_size();
        let data = heap_caps_malloc(size, PSRAM).cast::<u8>();
        if data.is_null() {
            return 0x101;
        }
        let result = if !CORE.with(|| gb_emulator_state_copy(data, size)) {
            -1
        } else if slot != 0 {
            game_storage_write_checkpoint(
                &raw const CURRENT,
                slot,
                RomIdentity {
                    crc: CRC,
                    rom_size: SIZE as u32,
                },
                data,
                size,
            )
        } else {
            game_storage_save_state(&raw const CURRENT, CRC, SIZE as u32, data, size)
        };
        heap_caps_free(data.cast());
        match (result, slot) {
            (0, 0) => log!(
                b'I',
                c"STATE_SAVED,game,%s,bytes,%zu",
                game_session_name(),
                size
            ),
            (0, _) => log!(b'I', c"SLOT_SAVED,slot,%u,bytes,%zu", slot, size),
            (_, 0) => log!(b'E', c"STATE_SAVE_FAILED,error,%d", result),
            _ => {}
        }
        result
    }
}

fn restore(slot: u32, data: *const u8, size: usize) -> i32 {
    // SAFETY: The load initialized size bytes and the drained battery buffer is exclusive under CORE.
    CORE.with(|| unsafe {
        if !gb_emulator_state_load(data, size) {
            return 0x103;
        }
        if slot != 0 && saves::BATTERY != 0 {
            if !gb_emulator_save_copy(saves::BUFFER, saves::CAPACITY) {
                return -1;
            }
            saves::PENDING = true;
        }
        0
    })
}

#[unsafe(no_mangle)]
extern "C" fn inkboy_game_read_state(slot: u32) -> i32 {
    // SAFETY: The paused session owns CURRENT and the new allocation through load, restore and release.
    unsafe {
        let size = gb_emulator_state_size();
        let data = heap_caps_malloc(size, PSRAM).cast::<u8>();
        if data.is_null() {
            return 0x101;
        }
        let mut result = if slot != 0 {
            game_storage_read_checkpoint(
                &raw const CURRENT,
                slot,
                RomIdentity {
                    crc: CRC,
                    rom_size: SIZE as u32,
                },
                data,
                size,
            )
        } else {
            game_storage_load_state(&raw const CURRENT, CRC, SIZE as u32, data, size)
        };
        if result == 0 {
            result = restore(slot, data, size)
        }
        heap_caps_free(data.cast());
        match (result, slot) {
            (0, 0) => log!(
                b'I',
                c"STATE_LOADED,game,%s,bytes,%zu",
                game_session_name(),
                size
            ),
            (0, _) => log!(b'I', c"SLOT_LOADED,slot,%u,bytes,%zu", slot, size),
            _ => {}
        }
        result
    }
}

/// # Safety
/// A non-null output points to one writable boolean.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_session_slot_exists(slot: u32, exists: *mut bool) -> i32 {
    if exists.is_null() || !(1..=3).contains(&slot) {
        return 0x102;
    }
    // SAFETY: The checked slot query borrows live session metadata and the caller's writable flag.
    unsafe {
        exists.write(false);
        if !READY.load(SeqCst) {
            return 0x103;
        }
        game_storage_has_checkpoint(
            &raw const CURRENT,
            slot,
            RomIdentity {
                crc: CRC,
                rom_size: SIZE as u32,
            },
            gb_emulator_state_size(),
            exists,
        )
    }
}
