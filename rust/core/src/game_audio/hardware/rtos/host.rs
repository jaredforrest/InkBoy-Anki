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
    // SAFETY: The host fake sizes its own storage from the block count and AudioBlock size.
    unsafe { xQueueCreate(n, size) }
}
pub(super) fn binary() -> Handle {
    // SAFETY: The host allocates the completion semaphore without caller storage.
    unsafe { xSemaphoreCreateBinary() }
}
pub(super) fn mutex() -> Handle {
    // SAFETY: Creation returns an opaque mutex owned by the lifecycle slot.
    unsafe { xSemaphoreCreateMutex() }
}
pub(super) fn take(h: Handle) {
    // SAFETY: The lifecycle retains the mutex or completion semaphore throughout this blocking take.
    unsafe {
        xSemaphoreTake(h, u32::MAX);
    }
}
pub(super) fn give(h: Handle) {
    // SAFETY: Cleanup waits for the worker completion handoff before disposing of synchronization objects.
    unsafe {
        xSemaphoreGive(h);
    }
}
pub(super) fn send(h: Handle, data: *const c_void) -> bool {
    // SAFETY: The live host queue synchronously copies the single AudioBlock supplied by the submitter.
    unsafe { xQueueSend(h, data, 0) == 1 }
}
pub(super) fn delete_queue(h: Handle) {
    // SAFETY: Cleanup takes the queue slot once after the worker and submitters have finished.
    unsafe { vQueueDelete(h) }
}
pub(super) fn delete_task() {
    // SAFETY: The host task API accepts null for the calling worker.
    unsafe { vTaskDelete(ptr::null_mut()) }
}
pub(super) fn delete_sem(h: Handle) {
    // SAFETY: Cleanup removed this handle from exactly one host semaphore slot.
    unsafe { vSemaphoreDelete(h) }
}
pub(super) fn spawn(f: Entry, cfg: Config, out: *mut Handle, _: u32) -> bool {
    // SAFETY: The static worker ignores its null argument. The task slot is writable during startup.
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
    // SAFETY: The notifying caller pins the task through a user reservation or the stop mutex.
    unsafe {
        xTaskNotifyGive(h);
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_wait() {
    // SAFETY: The simulated worker consumes only its own notifications outside the state lock.
    unsafe {
        ulTaskNotifyTake(1, u32::MAX);
    }
}
