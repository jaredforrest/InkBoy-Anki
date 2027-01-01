use super::{
    Adaptive, Config, Handle, esp_timer_get_time, fast_display_full, fast_display_pending,
    fast_display_set_gray_adaptive, fast_display_set_gray_config, fast_display_set_gray_holds,
    fast_display_update, fast_display_wait_slot, patterns, ptr, screen_panel, screen_video, sdk,
    ssd1681_create, ssd1681_destroy, ssd1681_enable_continuous_play, ssd1681_power_on,
};
use inkboy_core::display_preset::display_preset_default;
pub(super) const GRAY: u32 = 1;
pub(super) const TIMEOUT: i32 = sdk::ESP_ERR_TIMEOUT as i32;
pub(super) type Status = Result<(), i32>;
pub(super) fn check(code: i32) -> Status {
    if code == 0 { Ok(()) } else { Err(code) }
}
pub(super) fn now() -> i64 {
    // SAFETY: The SDK clock returns microseconds by value without caller storage.
    unsafe { esp_timer_get_time() }
}

pub(super) struct Profile {
    pub tuning: Config,
    pub holds: u32,
    pub adaptive: Adaptive,
    pub strength: u32,
    pub immediate: u32,
}
impl Profile {
    pub fn inherited() -> Self {
        // Both records are byte-aligned integer fields. Read at offsets
        // extracted from the same SDK used to verify their layouts.
        // SAFETY: The built-in gray preset is a static descriptor with the target tuning layout.
        unsafe {
            let bytes = &(*display_preset_default(GRAY)).gray;
            Self {
                tuning: bytes
                    .as_ptr()
                    .add(sdk::GRAY_PROFILE_T_tuning)
                    .cast::<Config>()
                    .read(),
                adaptive: bytes
                    .as_ptr()
                    .add(sdk::GRAY_PROFILE_T_adaptive)
                    .cast::<Adaptive>()
                    .read(),
                holds: u16::from_le_bytes([
                    bytes[sdk::GRAY_PROFILE_T_holds_lo],
                    bytes[sdk::GRAY_PROFILE_T_holds_hi],
                ])
                .into(),
                strength: bytes[sdk::GRAY_PROFILE_T_strength].into(),
                immediate: bytes[sdk::GRAY_PROFILE_T_immediate].into(),
            }
        }
    }
    pub fn configure(&self, adaptive: bool) -> Status {
        // SAFETY: The owner retains this profile while the display copies its tuning and optional adaptive values.
        unsafe {
            check(fast_display_set_gray_config(&self.tuning))?;
            check(fast_display_set_gray_holds(self.holds))?;
            if adaptive {
                check(fast_display_set_gray_adaptive(&self.adaptive))?;
            }
        }
        Ok(())
    }
}
pub(super) struct Display {
    pub panel: *mut u8,
    pub handle: Handle,
}
impl Display {
    pub fn new() -> Self {
        // SAFETY: Before rendering the probe owns the complete SDK-sized video buffer and panel workspace.
        unsafe {
            screen_video().write_bytes(0, sdk::GB_VIDEO_SIZE);
            Self {
                panel: screen_panel(),
                handle: ptr::null_mut(),
            }
        }
    }
    pub fn start(&mut self, mode: u32) -> Status {
        // SAFETY: The handle slot is writable and each panel operation follows successful creation.
        unsafe {
            check(ssd1681_create(ptr::null(), &mut self.handle))?;
            check(ssd1681_enable_continuous_play(self.handle))?;
            check(ssd1681_power_on(self.handle))?;
            check(fast_display_full(self.handle, self.panel, mode))
        }
    }
    pub fn wait(&self, next: &mut i64) {
        fast_display_wait_slot(self.handle, *next);
        *next = patterns::next_image(*next, now());
    }
    pub fn update(&self) -> Status {
        // SAFETY: The probe owns the open display and retains its panel image during the update.
        check(unsafe { fast_display_update(self.handle, self.panel) })
    }
    pub fn pending(&self) -> bool {
        fast_display_pending(self.handle) != 0
    }
    pub fn close(self) -> i32 {
        // SAFETY: The probe retires the display handle after its final operation.
        unsafe { ssd1681_destroy(self.handle) }
    }
}
