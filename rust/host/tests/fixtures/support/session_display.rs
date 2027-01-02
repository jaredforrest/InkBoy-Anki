//! Shared virtual screen and the Home menu handoff.
use inkboy_core::screen_draw::screen_draw_rows;
unsafe extern "C" {
    pub static mut host_clock_us: i64;
    pub fn host_fakes_reset();
    pub fn screen_close() -> bool;
    pub fn screen_failed() -> bool;
    pub fn screen_pending() -> u32;
    pub fn screen_service() -> i32;
    fn screen_panel() -> *mut u8;
    fn screen_present(changed: bool) -> bool;
}
pub fn home(all: bool) {
    let items = [c"RESUME GAME", c"GAMES", c"SETTINGS", c"POWER OFF"].map(|s| s.as_ptr());
    // SAFETY: The fixture owns the panel and the label count fits the four static C strings.
    unsafe {
        screen_draw_rows(
            screen_panel().cast(),
            c"HOME".as_ptr(),
            c"".as_ptr(),
            inkboy_core::menu_transfer::MenuRows::prefix(items.as_ptr(), if all { 4 } else { 1 }),
            0,
        );
        assert!(screen_present(true));
    }
}
