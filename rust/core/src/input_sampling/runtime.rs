//! Single producer (button task), single consumer (player task).
use super::{inkboy_input_handled, inkboy_input_quiet};
use core::{
    ffi::{c_char, c_void},
    ptr,
    sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::SeqCst},
};
type Handle = *mut c_void;
static GAME: AtomicBool = AtomicBool::new(false);
static EVENTS: [AtomicU32; 32] = [const { AtomicU32::new(0) }; 32];
static READ: AtomicU32 = AtomicU32::new(0);
static WRITE: AtomicU32 = AtomicU32::new(0);
static WAITER: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static TASK: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
#[cfg(target_arch = "xtensa")]
use crate::target_abi::sdk::{CONFIG_FREERTOS_HZ, WIRED_PAD_INT, WS154_BTN_BOOT, WS154_BTN_PWR};
#[cfg(not(target_arch = "xtensa"))]
const CONFIG_FREERTOS_HZ: usize = 1000;
#[cfg(not(target_arch = "xtensa"))]
const PINS: [i32; 3] = [0, 18, 44];
#[cfg(target_arch = "xtensa")]
const PINS: [i32; 3] = [
    WS154_BTN_BOOT as i32,
    WS154_BTN_PWR as i32,
    WIRED_PAD_INT as i32,
];
unsafe extern "C" {
    fn gpio_get_level(pin: i32) -> i32;
    fn vTaskDelay(ticks: u32);
    fn controller_raw() -> u8;
    fn controller_reports() -> u32;
    fn controller_connected() -> bool;
    fn controller_toggle_usb() -> i32;
    fn controller_wake();
    #[cfg(feature = "diagnostics")]
    fn diagnostics_gpio(pin: i32) -> i32;
}
macro_rules! log{
 ($level:expr,$tag:expr,$fmt:expr $(,$arg:expr)*)=>{{
 #[cfg(target_arch="xtensa")]
 unsafe{unsafe extern "C"{fn esp_log_write(level:i32,tag:*const c_char,fmt:*const c_char,...);}
 esp_log_write(if $level==b'W'{2}else{3},$tag.as_ptr(),$fmt.as_ptr() $(,$arg)*);}
 #[cfg(not(target_arch="xtensa"))]
 unsafe{unsafe extern "C"{fn host_log(level:c_char,tag:*const c_char,fmt:*const c_char,...);}
 host_log($level as c_char,$tag.as_ptr(),$fmt.as_ptr() $(,$arg)*);}
 }}
}
mod mapping;
mod rtos;
mod watch;
fn down(pin: i32) -> bool {
    #[cfg(feature = "diagnostics")]
    {
        // SAFETY: The diagnostics bridge samples only the fixed board input pins.
        let value = unsafe { diagnostics_gpio(pin) };
        if value >= 0 {
            return value == 0;
        }
    }
    // SAFETY: Each caller selects a GPIO from PINS and the level query takes no output buffer.
    unsafe { gpio_get_level(pin) == 0 }
}
fn ticks(ms: u64) -> u32 {
    (ms * CONFIG_FREERTOS_HZ as u64 / 1000) as u32
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_input_delay(ms: u32) {
    // SAFETY: Input waits run in task context and pass FreeRTOS ticks.
    unsafe { vTaskDelay(ticks(ms.into())) }
}
#[unsafe(no_mangle)]
extern "C" fn input_notify() {
    let h = WAITER.load(SeqCst);
    if !h.is_null() {
        rtos::give(h)
    }
}
#[unsafe(no_mangle)]
extern "C" fn input_wait(deadline: i64) {
    let now = super::esp_timer_get_time();
    let h = WAITER.load(SeqCst);
    if h.is_null() || deadline <= now {
        return;
    }
    let ms = deadline.abs_diff(now).div_ceil(1000);
    rtos::take(
        h,
        if deadline == i64::MAX || ms >= 86_400_000 {
            u32::MAX
        } else {
            ticks(ms)
        },
    );
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_input_enqueue(event: u32) {
    let write = WRITE.load(SeqCst);
    if write.wrapping_sub(READ.load(SeqCst)) >= 32 {
        return;
    }
    EVENTS[write as usize % 32].store(event, SeqCst);
    #[cfg(feature = "diagnostics")]
    log!(
        b'I',
        c"test",
        c"PLAYER_BUTTON,event,%u,game,%u",
        event,
        GAME.load(SeqCst) as u32
    );
    WRITE.store(write.wrapping_add(1), SeqCst);
    input_notify()
}
#[unsafe(no_mangle)]
extern "C" fn input_hardware_event() -> u32 {
    let read = READ.load(SeqCst);
    if read == WRITE.load(SeqCst) {
        return 0;
    }
    let event = EVENTS[read as usize % 32].load(SeqCst);
    READ.store(read.wrapping_add(1), SeqCst);
    if event == 5 {
        // SAFETY: Only the player consuming a PC chord requests a USB mode change, outside the ISR.
        unsafe {
            controller_toggle_usb();
        }
    }
    event
}
#[unsafe(no_mangle)]
extern "C" fn input_set_gameplay(on: bool) {
    if on {
        // SAFETY: The player activates the controller from task context before publishing GAME.
        unsafe { controller_wake() }
    }
    GAME.store(on, SeqCst)
}
#[unsafe(no_mangle)]
extern "C" fn input_clear_events() {
    while input_hardware_event() != 0 {}
}
#[unsafe(no_mangle)]
extern "C" fn input_discard_menu_events() {
    READ.store(WRITE.load(SeqCst), SeqCst);
    inkboy_input_handled()
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_input_button_down(index: u32) -> bool {
    down(PINS[usize::from(index != 0)])
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_input_wired_int_low() -> bool {
    down(PINS[2])
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_input_gameplay() -> bool {
    GAME.load(SeqCst)
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_input_log_wired_failure() {
    log!(b'W', c"player", c"PLAYER_WIRED,read,failed");
}
#[unsafe(no_mangle)]
extern "C" fn input_board_idle() -> bool {
    inkboy_input_quiet() && !GAME.load(SeqCst) && READ.load(SeqCst) == WRITE.load(SeqCst)
}
#[unsafe(no_mangle)]
extern "C" fn input_connected() -> bool {
    // SAFETY: The backend returns a connection snapshot by value, including while disconnected.
    unsafe { controller_connected() }
}
#[unsafe(no_mangle)]
extern "C" fn input_report_count() -> u32 {
    // SAFETY: This counter query copies the controller report count without borrowing its storage.
    unsafe { controller_reports() }
}
