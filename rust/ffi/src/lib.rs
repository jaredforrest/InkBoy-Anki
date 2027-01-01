#![cfg_attr(target_arch = "xtensa", no_std)]

// Link the core C exports into this static archive, including builds without snapshot support.
use inkboy_core as _;

#[cfg(target_arch = "xtensa")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    unsafe extern "C" {
        fn abort() -> !;
    }
    // SAFETY: The target C runtime supplies a non-returning abort with no arguments.
    unsafe { abort() }
}

#[cfg(target_arch = "xtensa")]
mod platform;

// Only the standalone SQLite build uses SQLITE_OS_OTHER. Host tools link
// SQLite's own OS entry points even when Cargo unifies snapshot features.
#[cfg(feature = "snapshot")]
#[unsafe(no_mangle)]
unsafe extern "C" fn sqlite3_os_init() -> i32 {
    // SAFETY: called exclusively during SQLite's single-threaded initialization.
    unsafe { inkboy_core::snapshot_vfs::sqlite3_os_init() }
}

#[cfg(feature = "snapshot")]
#[unsafe(no_mangle)]
extern "C" fn sqlite3_os_end() -> i32 {
    inkboy_core::snapshot_vfs::sqlite3_os_end()
}
