use super::{
    GameEntry, NOT_FOUND, game_session_ensure_saved, game_storage_load_save, game_storage_read,
    gb_emulator_rom_save_size, heap_caps_free, heap_caps_malloc, inkboy_game_install, notice, ptr,
};

struct Allocation(*mut u8);
impl Allocation {
    fn new(size: usize) -> Self {
        Self(if size == 0 {
            ptr::null_mut()
        } else {
            unsafe { heap_caps_malloc(size, (1 << 10) | (1 << 2)) }.cast()
        })
    }
    fn take(mut self) -> *mut u8 {
        core::mem::replace(&mut self.0, ptr::null_mut())
    }
}
impl Drop for Allocation {
    fn drop(&mut self) {
        unsafe {
            heap_caps_free(self.0.cast());
        }
    }
}
unsafe fn read_rom(entry: *const GameEntry) -> Option<(Allocation, usize)> {
    let mut rom = Allocation(ptr::null_mut());
    let mut rom_size = 0;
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

/// # Safety
/// Entry must identify a valid game and remain readable throughout the switch.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_game_load(entry: *const GameEntry) -> bool {
    if !game_session_ensure_saved() {
        return false;
    }
    let Some((rom, rom_size)) = (unsafe { read_rom(entry) }) else {
        return false;
    };
    let save_size = unsafe { gb_emulator_rom_save_size(rom.0, rom_size) };
    let save = Allocation::new(save_size);
    let snapshot = Allocation::new(save_size);
    let mut loaded = 0;
    let mut have_save = false;
    if save_size != 0 {
        let error = if save.0.is_null() || snapshot.0.is_null() {
            0x101
        } else {
            unsafe {
                game_storage_load_save(entry, rom.0, rom_size, save.0, save_size, &mut loaded)
            }
        };
        have_save = error == 0;
        if error != 0 && error != NOT_FOUND {
            notice(
                c"SAVE ERROR",
                c"EXISTING SAVE IS UNREADABLE",
                c"SAVE FILE WAS NOT OVERWRITTEN",
            );
            return false;
        }
    }
    // The emulator worker takes ownership only after all allocation and file
    // checks succeed. Until then, the previous game and save remain intact.
    let ok = unsafe {
        inkboy_game_install(
            entry,
            rom.take(),
            rom_size,
            save.take(),
            save_size,
            snapshot.take(),
            have_save,
            loaded,
        )
    };
    if !ok {
        notice(
            c"ROM ERROR",
            c"CARTRIDGE COULD NOT START",
            c"CHOOSE ANOTHER GAME",
        );
    }
    ok
}
