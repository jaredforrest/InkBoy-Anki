//! One manually requested full refresh, isolated from the game firmware.
#![cfg_attr(target_arch = "xtensa", no_std)]

#[cfg(target_arch = "xtensa")]
#[path = "../../main/gdem_panel.rs"]
mod gdem_panel;
#[cfg(target_arch = "xtensa")]
mod sdk {
    include!(env!("INKBOY_TARGET_ABI"));
}
#[cfg(target_arch = "xtensa")]
mod board;
#[cfg(any(test, target_arch = "xtensa"))]
mod pattern;
#[cfg(target_arch = "xtensa")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    unsafe extern "C" {
        fn abort() -> !;
    }
    // SAFETY: The linked runtime abort entry takes no arguments and never returns.
    unsafe { abort() }
}
#[cfg(any(test, target_arch = "xtensa"))]
mod trigger;
