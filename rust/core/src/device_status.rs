//! Status queries shared by the device UI, display and event workers.
unsafe extern "C" {
    // ESP-IDF supplies a monotonic microsecond counter with no pointer arguments.
    // It can be read concurrently by tasks and interrupt handlers.
    #[cfg(any(
        target_arch = "xtensa",
        feature = "menu",
        feature = "input-mapping",
        feature = "board-power",
        feature = "controller",
        feature = "gray-ui",
        feature = "fast-display",
        feature = "epd-present",
    ))]
    pub(crate) safe fn esp_timer_get_time() -> i64;

    // epd_present::screen reads the atomic failure flag even before screen open.
    // This query neither borrows the display nor requires the display lock.
    pub(crate) safe fn screen_failed() -> bool;
}
