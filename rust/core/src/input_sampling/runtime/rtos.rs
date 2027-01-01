#[cfg(target_arch = "xtensa")]
use super::c_void;
use super::{Handle, SeqCst, TASK, WAITER, c_char, ptr};
type Entry = unsafe extern "C" fn(Handle);
#[cfg(target_arch = "xtensa")]
unsafe extern "C" {
    fn xQueueGenericCreate(n: u32, size: u32, kind: u8) -> Handle;
    fn xQueueSemaphoreTake(h: Handle, t: u32) -> i32;
    fn xQueueGenericSend(h: Handle, data: *const c_void, t: u32, pos: i32) -> i32;
    fn xQueueGiveFromISR(h: Handle, woken: *mut i32) -> i32;
    fn _frxt_setup_switch();
    fn xTaskGenericNotify(h: Handle, index: u32, value: u32, action: i32, prior: *mut u32) -> i32;
    fn vTaskGenericNotifyGiveFromISR(h: Handle, index: u32, woken: *mut i32);
    fn ulTaskGenericNotifyTake(index: u32, clear: i32, t: u32) -> u32;
    fn xTaskCreatePinnedToCore(
        f: Entry,
        name: *const c_char,
        stack: u32,
        arg: Handle,
        priority: u32,
        out: *mut Handle,
        core: i32,
    ) -> i32;
}
#[cfg(not(target_arch = "xtensa"))]
unsafe extern "C" {
    fn xSemaphoreCreateBinary() -> Handle;
    fn xSemaphoreTake(h: Handle, t: u32) -> i32;
    fn xSemaphoreGive(h: Handle) -> i32;
    fn xSemaphoreGiveFromISR(h: Handle, woken: *mut i32) -> i32;
    fn xTaskNotifyGive(h: Handle) -> i32;
    fn vTaskNotifyGiveFromISR(h: Handle, woken: *mut i32);
    fn ulTaskNotifyTake(clear: i32, t: u32) -> u32;
    fn xTaskCreate(
        f: Entry,
        name: *const c_char,
        stack: u32,
        arg: Handle,
        priority: u32,
        out: *mut Handle,
    ) -> i32;
}
pub(super) fn binary() -> Handle {
    #[cfg(target_arch = "xtensa")]
    // SAFETY: A FreeRTOS binary semaphore has length one, zero payload bytes and queue type three.
    unsafe {
        return xQueueGenericCreate(1, 0, 3);
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: The host shim allocates an empty semaphore and startup checks allocation failure.
    unsafe {
        xSemaphoreCreateBinary()
    }
}
pub(super) fn take(h: Handle, t: u32) {
    #[cfg(target_arch = "xtensa")]
    // SAFETY: input_wait passes the non-null WAITER semaphore retained for the task lifetime.
    unsafe {
        xQueueSemaphoreTake(h, t);
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: input_wait checks the host semaphore handle and runs in consumer context.
    unsafe {
        xSemaphoreTake(h, t);
    }
}
pub(super) fn give(h: Handle) {
    #[cfg(target_arch = "xtensa")]
    // SAFETY: WAITER is a live binary semaphore, so posting to the back copies no payload.
    unsafe {
        xQueueGenericSend(h, ptr::null(), 0, 0);
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: input_notify checks the persistent host semaphore handle before posting.
    unsafe {
        xSemaphoreGive(h);
    }
}
#[unsafe(no_mangle)]
extern "C" fn input_watch_wake() {
    let h = TASK.load(SeqCst);
    if h.is_null() {
        return;
    }
    #[cfg(target_arch = "xtensa")]
    // SAFETY: TASK names the permanent watcher, index zero accepts increment with no prior output.
    unsafe {
        xTaskGenericNotify(h, 0, 0, 2, ptr::null_mut());
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: The fixture installs its watcher handle before dispatching wake notifications.
    unsafe {
        xTaskNotifyGive(h);
    }
}
pub(super) fn wait(t: u32) -> u32 {
    #[cfg(target_arch = "xtensa")]
    // SAFETY: The watcher takes its own slot zero, clearing the count on return.
    unsafe {
        return ulTaskGenericNotifyTake(0, 1, t);
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: The host watcher waits on its own notification count.
    unsafe {
        ulTaskNotifyTake(1, t)
    }
}
pub(super) fn interrupt(task: bool) {
    let h = if task { &TASK } else { &WAITER }.load(SeqCst);
    if h.is_null() {
        return;
    }
    let mut woken = 0;
    #[cfg(target_arch = "xtensa")]
    // SAFETY: The ISR selects a live watcher or semaphore and lends the scheduler a writable flag.
    unsafe {
        if task {
            vTaskGenericNotifyGiveFromISR(h, 0, &mut woken)
        } else {
            xQueueGiveFromISR(h, &mut woken);
        }
        if woken != 0 {
            _frxt_setup_switch();
        }
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: TASK and WAITER are paired with their respective host ISR calls and woken is local.
    unsafe {
        if task {
            vTaskNotifyGiveFromISR(h, &mut woken)
        } else {
            xSemaphoreGiveFromISR(h, &mut woken);
        }
    }
}
pub(super) fn start(f: Entry) -> bool {
    let name = c"player_buttons".as_ptr();
    // FreeRTOS writes the handle before scheduling the task.
    let out = TASK.as_ptr();
    #[cfg(target_arch = "xtensa")]
    // SAFETY: Startup creates one permanent watcher ignoring its null argument before arming inputs.
    unsafe {
        return xTaskCreatePinnedToCore(f, name, 2048, ptr::null_mut(), 2, out, i32::MAX) == 1;
    }
    #[cfg(not(target_arch = "xtensa"))]
    // SAFETY: The host scheduler writes TASK before starting watch, which ignores its null argument.
    unsafe {
        xTaskCreate(f, name, 2048, ptr::null_mut(), 2, out) == 1
    }
}
