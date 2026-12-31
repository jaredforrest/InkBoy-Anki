//! Match the host FreeRTOS fakes. They use ordinary queue and task functions.
use super::{AtomicBool, Config, Entry, Handle, SeqCst, c_char, c_void, ptr};
pub(super) const MEMORY: [u32; 2] = [3, 6];
unsafe extern "C" {
    fn xSemaphoreCreateBinary() -> Handle;
    fn xSemaphoreCreateMutex() -> Handle;
    fn xSemaphoreTake(h: Handle, t: u32) -> i32;
    fn xSemaphoreGive(h: Handle) -> i32;
    fn xQueueCreate(n: u32, size: u32) -> Handle;
    fn xQueueSend(h: Handle, data: *const c_void, t: u32) -> i32;
    fn vQueueDelete(h: Handle);
    fn vSemaphoreDelete(h: Handle);
    fn vTaskDelete(h: Handle);
    fn xTaskCreatePinnedToCore(
        f: Entry,
        name: *const c_char,
        stack: u32,
        arg: Handle,
        priority: u32,
        out: *mut Handle,
        core: i32,
    ) -> i32;
    fn xTaskNotifyGive(h: Handle) -> i32;
    fn ulTaskNotifyTake(clear: i32, t: u32) -> u32;
}
static BUSY: AtomicBool = AtomicBool::new(false);
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_lock() {
    while BUSY.swap(true, SeqCst) {
        core::hint::spin_loop()
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_unlock() {
    BUSY.store(false, SeqCst)
}
pub(super) fn queue(n: u32, size: u32, _: u32) -> Handle {
    unsafe { xQueueCreate(n, size) }
}
pub(super) fn binary() -> Handle {
    unsafe { xSemaphoreCreateBinary() }
}
pub(super) fn mutex() -> Handle {
    unsafe { xSemaphoreCreateMutex() }
}
pub(super) fn take(h: Handle) {
    unsafe {
        xSemaphoreTake(h, u32::MAX);
    }
}
pub(super) fn give(h: Handle) {
    unsafe {
        xSemaphoreGive(h);
    }
}
pub(super) fn send(h: Handle, data: *const c_void) -> bool {
    unsafe { xQueueSend(h, data, 0) == 1 }
}
pub(super) fn delete_queue(h: Handle) {
    unsafe { vQueueDelete(h) }
}
pub(super) fn delete_task() {
    unsafe { vTaskDelete(ptr::null_mut()) }
}
pub(super) fn delete_sem(h: Handle) {
    unsafe { vSemaphoreDelete(h) }
}
pub(super) fn spawn(f: Entry, cfg: Config, out: *mut Handle, _: u32) -> bool {
    unsafe {
        xTaskCreatePinnedToCore(
            f,
            c"game_audio".as_ptr(),
            cfg.stack,
            ptr::null_mut(),
            cfg.priority,
            out,
            cfg.core,
        ) == 1
    }
}
pub(super) fn notify(h: Handle) {
    unsafe {
        xTaskNotifyGive(h);
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_wait() {
    unsafe {
        ulTaskNotifyTake(1, u32::MAX);
    }
}
