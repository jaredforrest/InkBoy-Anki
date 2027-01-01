use super::{Entry, fake_storage as card, ptr, unlocked};
use inkboy_core::game_transfer::RomIdentity;

fn slot_index(slot: u32) -> usize {
    unlocked();
    assert!((1..=3).contains(&slot));
    slot as usize - 1
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_save_state(
    _: *const Entry,
    _: u32,
    _: u32,
    payload: *const u8,
    size: usize,
) -> i32 {
    unlocked();
    assert!(size <= 16);
    // SAFETY: The input payload is separate from the 16-byte disk state bounded above.
    unsafe {
        card.state_writes += 1;
        if card.save_state_error != 0 {
            return card.save_state_error;
        }
        if size != 0 {
            ptr::copy_nonoverlapping(payload, (&raw mut card.disk_state).cast(), size);
        }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_load_state(
    _: *const Entry,
    _: u32,
    _: u32,
    payload: *mut u8,
    size: usize,
) -> i32 {
    unlocked();
    assert!(size <= 16);
    // SAFETY: The caller supplies writable payload space distinct from the bounded disk state.
    unsafe {
        card.state_reads += 1;
        if card.load_state_error != 0 {
            return card.load_state_error;
        }
        if size != 0 {
            ptr::copy_nonoverlapping((&raw const card.disk_state).cast(), payload, size);
        }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_has_state(
    _: *const Entry,
    _: u32,
    _: u32,
    _: usize,
    exists: *mut bool,
) -> i32 {
    // SAFETY: The synchronous query supplies a writable bool separate from the fixture state.
    unsafe {
        *exists = card.has_state;
        card.has_state_error
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_write_checkpoint(
    _: *const Entry,
    slot: u32,
    _: RomIdentity,
    payload: *const u8,
    size: usize,
) -> i32 {
    let i = slot_index(slot);
    assert!(size <= 16);
    // SAFETY: slot_index checked the index and the bounded input is separate from card.slots.
    unsafe {
        card.slot_writes += 1;
        if card.save_slot_error != 0 {
            return card.save_slot_error;
        }
        if size != 0 {
            ptr::copy_nonoverlapping(payload, (&raw mut card.slots[i]).cast(), size);
        }
        card.has_slot[i] = true;
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_read_checkpoint(
    _: *const Entry,
    slot: u32,
    _: RomIdentity,
    payload: *mut u8,
    size: usize,
) -> i32 {
    let i = slot_index(slot);
    assert!(size <= 16);
    // SAFETY: The checked slot holds 16 bytes and the caller owns size writable destination bytes.
    unsafe {
        card.slot_reads += 1;
        if card.load_slot_error != 0 {
            return card.load_slot_error;
        }
        if !card.has_slot[i] {
            return 0x105;
        }
        if size != 0 {
            ptr::copy_nonoverlapping((&raw const card.slots[i]).cast(), payload, size);
        }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_storage_has_checkpoint(
    _: *const Entry,
    slot: u32,
    _: RomIdentity,
    _: usize,
    exists: *mut bool,
) -> i32 {
    let i = slot_index(slot);
    // SAFETY: The checked slot is in bounds and exists points to the separate output flag.
    unsafe {
        *exists = card.has_slot[i];
        card.has_slot_error
    }
}
