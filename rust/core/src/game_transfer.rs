//! Shared transfer records for the independently linked session and storage backends.

/// Both checks must match before a state can be applied to this cartridge.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RomIdentity {
    pub crc: u32,
    pub rom_size: u32,
}

/// Battery storage and its separate initialized-byte count.
#[repr(C)]
pub struct SaveBuffer {
    pub data: *mut u8,
    pub capacity: usize,
    pub loaded: *mut usize,
}

/// Ownership passes to the game worker even on emulator initialization failure.
#[repr(C)]
pub struct Cartridge {
    pub rom: *mut u8,
    pub size: usize,
    pub save: *mut u8,
    pub capacity: usize,
    pub snapshot: *mut u8,
    pub have_save: bool,
    pub loaded: usize,
}
