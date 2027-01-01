use super::{
    GameEntry, NOT_FOUND, game_session_ensure_saved, game_storage_read, game_storage_read_battery,
    gb_emulator_rom_save_size, heap_caps_free, heap_caps_malloc, inkboy_install_cartridge, notice,
    ptr,
};
use crate::game_transfer::{Cartridge, SaveBuffer};

struct Allocation(*mut u8);
impl Allocation {
    fn new(size: usize) -> Self {
        Self(if size == 0 {
            ptr::null_mut()
        } else {
            // SAFETY: The capability bits request byte-addressable PSRAM and null is handled by the caller.
            unsafe { heap_caps_malloc(size, (1 << 10) | (1 << 2)) }.cast()
        })
    }
    fn take(mut self) -> *mut u8 {
        core::mem::replace(&mut self.0, ptr::null_mut())
    }
}
impl Drop for Allocation {
    fn drop(&mut self) {
        // SAFETY: The allocation is owned here or null after take, both accepted by heap_caps_free.
        unsafe {
            heap_caps_free(self.0.cast());
        }
    }
}
unsafe fn read_rom(entry: *const GameEntry) -> Option<(Allocation, usize)> {
    let mut rom = Allocation(ptr::null_mut());
    let mut rom_size = 0;
    // SAFETY: The game entry is readable and the separate local outputs receive the owned ROM and length.
    let error = unsafe { game_storage_read(entry, &mut rom.0, &mut rom_size) };
    if error != 0 {
        notice(
            c"ROM ERROR",
            if error == 0x106 {
                c"UNSUPPORTED OR INVALID CARTRIDGE"
            } else {
                c"CANNOT READ ROM FROM CARD"
            },
            c"DMG / DUAL MODE UP TO 2 MB",
        );
        return None;
    }
    Some((rom, rom_size))
}

unsafe fn prepare_cartridge(
    entry: *const GameEntry,
    rom: Allocation,
    rom_size: usize,
) -> Option<Cartridge> {
    // SAFETY: Successful game_storage_read returned the exact readable extent of the owned ROM.
    let save_size = unsafe { gb_emulator_rom_save_size(rom.0, rom_size) };
    let save = Allocation::new(save_size);
    let snapshot = Allocation::new(save_size);
    let mut loaded = 0;
    let mut have_save = false;
    if save_size != 0 {
        let error = if save.0.is_null() || snapshot.0.is_null() {
            0x101
        } else {
            // SAFETY: Both allocations succeeded and the save output is distinct from ROM and length storage.
            unsafe {
                game_storage_read_battery(
                    entry,
                    rom.0,
                    rom_size,
                    SaveBuffer {
                        data: save.0,
                        capacity: save_size,
                        loaded: &mut loaded,
                    },
                )
            }
        };
        have_save = error == 0;
        if error != 0 && error != NOT_FOUND {
            notice(
                c"SAVE ERROR",
                c"EXISTING SAVE IS UNREADABLE",
                c"SAVE FILE WAS NOT OVERWRITTEN",
            );
            return None;
        }
    }
    Some(Cartridge {
        rom: rom.take(),
        size: rom_size,
        save: save.take(),
        capacity: save_size,
        snapshot: snapshot.take(),
        have_save,
        loaded,
    })
}

/// # Safety
/// Entry must identify a valid game and remain readable throughout the switch.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_game_load(entry: *const GameEntry) -> bool {
    if !game_session_ensure_saved() {
        return false;
    }
    // SAFETY: The caller keeps the selected entry alive throughout loading.
    let Some((rom, rom_size)) = (unsafe { read_rom(entry) }) else {
        return false;
    };
    // SAFETY: read_rom owns the reported byte range and the entry is still borrowed.
    let Some(cartridge) = (unsafe { prepare_cartridge(entry, rom, rom_size) }) else {
        return false;
    };
    // The emulator worker takes ownership only after all allocation and file
    // checks succeed. Until then, the previous game and save remain intact.
    // SAFETY: take relinquishes each allocation exactly once to install, including its failure cleanup.
    let ok = unsafe { inkboy_install_cartridge(entry, cartridge) };
    if !ok {
        notice(
            c"ROM ERROR",
            c"CARTRIDGE COULD NOT START",
            c"CHOOSE ANOTHER GAME",
        );
    }
    ok
}
