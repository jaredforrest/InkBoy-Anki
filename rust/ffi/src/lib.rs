#![cfg_attr(target_arch = "xtensa", no_std)]

pub use inkboy_core::*;

#[cfg(target_arch = "xtensa")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    unsafe extern "C" {
        fn abort() -> !;
    }
    unsafe { abort() }
}

#[cfg(target_arch = "xtensa")]
mod platform;
