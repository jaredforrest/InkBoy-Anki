//! Shared display context. Menu, card, sweep and gameplay own it in turn.
//! Only the failure latch is read or written across tasks.
use super::{
    CLASSIC, Config, Handle, Mode, Presenter, View, c_char, epd_present, epd_present_clean,
    epd_present_close, epd_present_full_refresh, epd_present_lifetime_reached, epd_present_once,
    epd_present_partial_activations, epd_present_pending, epd_present_service,
    epd_present_service_deadline, epd_present_set_gray_source, epd_present_set_gray_view,
    epd_present_take, epd_present_updates, epd_present_wait_slot, ptr,
};
use crate::frame::PACKED_BYTES;
use core::sync::atomic::{AtomicBool, Ordering};
#[repr(align(4))]
struct Panel([u8; 5000]);
#[cfg_attr(target_arch = "xtensa", unsafe(link_section = ".dram1.inkboy_panel"))]
static mut PANEL: Panel = Panel([0; 5000]);
static mut PACKED: [u8; PACKED_BYTES] = [0; PACKED_BYTES];
#[repr(C)]
struct Video {
    previous: [u8; PACKED_BYTES],
    valid: bool,
}
crate::target_abi::layout!(Video,GB_VIDEO_SIZE,GB_VIDEO_ALIGN,previous=>GB_VIDEO_previous,valid=>GB_VIDEO_valid,);
static mut VIDEO: Video = Video {
    previous: [0; PACKED_BYTES],
    valid: false,
};
#[cfg_attr(
    target_arch = "xtensa",
    unsafe(link_section = ".ext_ram.bss.inkboy_shades")
)]
static mut SHADES: [u8; 8800] = [0; 8800];
static FAILED: AtomicBool = AtomicBool::new(false);
static mut DISPLAY: Presenter = Presenter {
    config: Config {
        frame: (&raw mut PANEL).cast(),
        mode,
        on_fail: screen_fail,
        log_tag: c"player".as_ptr(),
    },
    display: ptr::null_mut(),
    analog: false,
    mode: 0,
    dither_black: 0,
    dither_white: 0,
    updates: 0,
    settling: 0,
    last_drive: 0,
    gray_source: ptr::null(),
    gray_view: View {
        x: 0,
        y: 0,
        width: 0,
        height: 0,
    },
};
unsafe extern "C" {
    fn game_session_wake();
    fn fast_display_set_gray_game(image: *const u8);
    fn screen_draw_message(
        panel: *mut u8,
        title: *const c_char,
        a: *const c_char,
        b: *const c_char,
        footer: *const c_char,
    );
}
extern "C" fn mode() -> Mode {
    let config = crate::display_config::display_config_get();
    Mode {
        mode: config.mode,
        dither_black: config.dither_black_pulses,
        dither_white: config.dither_white_pulses,
    }
}
#[unsafe(no_mangle)]
extern "C" fn screen_panel() -> *mut u8 {
    // SAFETY: Form only the raw address of the static aligned panel, without borrowing its contents.
    unsafe { (&raw mut PANEL.0).cast() }
}
#[unsafe(no_mangle)]
extern "C" fn screen_packed_image() -> *mut u8 {
    (&raw mut PACKED).cast()
}
#[unsafe(no_mangle)]
extern "C" fn screen_video() -> *mut Video {
    &raw mut VIDEO
}
#[unsafe(no_mangle)]
extern "C" fn screen_failed() -> bool {
    FAILED.load(Ordering::SeqCst)
}
#[unsafe(no_mangle)]
extern "C" fn screen_fail() {
    FAILED.store(true, Ordering::SeqCst);
    // SAFETY: The session wake entry point checks task availability under its own lock.
    unsafe { game_session_wake() }
}
#[unsafe(no_mangle)]
extern "C" fn screen_card_buffer() -> *mut u8 {
    if mode().mode == 1 {
        (&raw mut SHADES).cast()
    } else {
        ptr::null_mut()
    }
}
#[unsafe(no_mangle)]
extern "C" fn screen_use_card_shades(enabled: bool, rotated: bool) {
    let body = View {
        x: 0,
        y: if rotated { 24 } else { 0 },
        width: 200,
        height: 176,
    };
    let (src, view) = if enabled {
        ((&raw const SHADES).cast(), body)
    } else {
        (ptr::null(), CLASSIC)
    };
    // SAFETY: The static shades array covers the entire 200 by 176 body in either orientation.
    unsafe { epd_present_set_gray_view(&raw mut DISPLAY, src, view) }
}
macro_rules! delegate{
 ($name:ident($($arg:ident:$ty:ty),*) -> $result:ty,$method:ident)=>{
 #[unsafe(no_mangle)]
 extern "C" fn $name($($arg:$ty),*)->$result{
 // SAFETY: The foreground task owns DISPLAY and forwards the frame or handle under the presenter contract.
 unsafe{$method(&raw mut DISPLAY,$($arg),*)}
 }
 };
}
delegate!(
    screen_set_gray_source(image: *const u8) -> (),
    epd_present_set_gray_source
);
delegate!(
    screen_full_refresh(display: Handle) -> i32,
    epd_present_full_refresh
);
delegate!(screen_partial_activations()->u32,epd_present_partial_activations);
delegate!(screen_lifetime_reached()->bool,epd_present_lifetime_reached);
delegate!(screen_updates()->u32,epd_present_updates);
delegate!(screen_pending()->u32,epd_present_pending);
delegate!(screen_wait_slot(deadline: i64) -> (), epd_present_wait_slot);
delegate!(screen_close()->bool,epd_present_close);
delegate!(
    screen_take_display(display: Handle, updates: u32, analog: bool) -> bool,
    epd_present_take
);
delegate!(screen_present(changed: bool) -> bool, epd_present);
delegate!(screen_service_deadline()->i64,epd_present_service_deadline);
delegate!(screen_service()->i32,epd_present_service);
delegate!(screen_clean()->i32,epd_present_clean);
#[unsafe(no_mangle)]
extern "C" fn screen_prompt(title: *const c_char, detail: *const c_char) -> bool {
    // SAFETY: The foreground task lends a full panel and live terminated strings through drawing.
    unsafe { screen_draw_message(screen_panel(), title, detail, c"".as_ptr(), c"".as_ptr()) }
    screen_present(true)
}
#[unsafe(no_mangle)]
extern "C" fn screen_message(
    title: *const c_char,
    a: *const c_char,
    b: *const c_char,
    footer: *const c_char,
) -> bool {
    // SAFETY: Null clears the previous source before the foreground switches to message rendering.
    unsafe { fast_display_set_gray_game(ptr::null()) }
    if !screen_close() {
        return false;
    }
    // SAFETY: The closed presenter owns the panel and the title remains terminated through logging.
    unsafe {
        screen_draw_message(screen_panel(), title, a, b, footer);
        epd_present_once(&raw mut DISPLAY, title)
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_menu_log_selection(title: *const c_char, selected: u32, item: *const c_char) {
    log!(
        b'I',
        c"player".as_ptr(),
        c"PLAYER_MENU,%s,selected,%u,item,%s",
        title,
        selected,
        item
    );
}
