use super::{c_char, c_void, sdk};
#[repr(C)]
pub struct Buffers {
    pub tx: u32,
    pub rx: u32,
}
const _: () = {
    assert!(core::mem::size_of::<Buffers>() == sdk::PROBE_JTAG_SIZE);
    assert!(core::mem::align_of::<Buffers>() == sdk::PROBE_JTAG_ALIGN);
    assert!(core::mem::offset_of!(Buffers, tx) == sdk::PROBE_JTAG_tx_buffer_size);
    assert!(core::mem::offset_of!(Buffers, rx) == sdk::PROBE_JTAG_rx_buffer_size);
};
pub type Handle = *mut c_void;
unsafe extern "C" {
    pub static _binary_probe_rom_start: u8;
    pub static _binary_probe_rom_end: u8;
    pub fn gb_emulator_init(rom: *const u8, size: usize) -> bool;
    pub fn gb_emulator_frame(skip: bool) -> bool;
    pub fn gb_emulator_pixels() -> *const u8;
    pub fn ws154_power_latch_on(pin: i32) -> i32;
    pub fn gpio_deep_sleep_hold_dis();
    pub fn gpio_hold_dis(pin: i32) -> i32;
    pub fn usb_serial_jtag_driver_install(config: *const Buffers) -> i32;
    pub fn usb_serial_jtag_write_bytes(data: *const u8, size: usize, ticks: u32) -> i32;
    pub fn usb_serial_jtag_read_bytes(data: *mut u8, size: u32, ticks: u32) -> i32;
    pub fn esp_log_level_set(tag: *const c_char, level: i32);
    pub fn esp_timer_get_time() -> i64;
    pub fn vTaskDelay(ticks: u32);
    pub fn vTaskDelete(task: Handle);
    pub fn xTaskCreatePinnedToCore(
        task: extern "C" fn(Handle),
        name: *const c_char,
        stack: u32,
        arg: Handle,
        priority: u32,
        handle: *mut Handle,
        core: i32,
    ) -> i32;
    pub fn ssd1681_gdem0189t61_vcom(code: u8) -> bool;
    pub fn ssd1681_create(config: *const c_void, display: *mut Handle) -> i32;
    pub fn ssd1681_enable_continuous_play(display: Handle) -> i32;
    pub fn ssd1681_power_on(display: Handle) -> i32;
    pub fn ssd1681_destroy(display: Handle) -> i32;
    pub fn screen_panel() -> *mut u8;
    pub fn screen_video() -> *mut u8;
    pub fn screen_packed_image() -> *mut u8;
    pub fn screen_draw_hud(panel: *mut u8, border: u32);
    pub fn screen_draw_gray_motion_labels(panel: *mut u8, state: u32, paused: bool);
    pub fn gb_video_convert_fast(video: *mut u8, packed: *const u8, panel: *mut u8) -> u32;
    pub fn gb_video_prepare_gray(video: *mut u8, packed: *const u8, panel: *mut u8) -> u32;
}
