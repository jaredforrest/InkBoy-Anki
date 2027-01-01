use crate::target_abi::sdk::{MALLOC_CAP_8BIT, MALLOC_CAP_INTERNAL, MALLOC_CAP_SPIRAM};
use super::{
    Config, Entry, Handle, c_char, c_void,
    ptr,
};
pub(super) const MEMORY: [u32; 2] = [
    (MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT) as u32,
    (MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT) as u32,
];
unsafe extern "C" {
    fn inkboy_state_lock();
    fn inkboy_state_unlock();
    fn xQueueGenericCreate(n: u32, size: u32, kind: u8) -> Handle;
    fn xQueueCreateMutex(kind: u8) -> Handle;
    fn xQueueSemaphoreTake(h: Handle, t: u32) -> i32;
    fn xQueueGenericSend(h: Handle, p: *const c_void, t: u32, pos: i32) -> i32;
    fn xQueueCreateWithCaps(n: u32, size: u32, caps: u32) -> Handle;
    fn vQueueDeleteWithCaps(q: Handle);
    fn vQueueDelete(h: Handle);
    fn vTaskDeleteWithCaps(h: Handle);
    fn xTaskCreatePinnedToCoreWithCaps(
        f: Entry,
        name: *const c_char,
        stack: u32,
        arg: Handle,
        priority: u32,
        out: *mut Handle,
        core: i32,
        caps: u32,
    ) -> i32;
    fn xTaskGenericNotify(h: Handle, index: u32, value: u32, action: i32, prior: *mut u32) -> i32;
    fn ulTaskGenericNotifyTake(index: u32, clear: i32, t: u32) -> u32;
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_lock() {
    // SAFETY: Audio state access enters the platform spinlock in task context.
    unsafe { inkboy_state_lock() }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_unlock() {
    // SAFETY: The state guard releases the lock on the acquiring task exactly once.
    unsafe { inkboy_state_unlock() }
}
pub(super) fn queue(n: u32, size: u32, caps: u32) -> Handle {
    // SAFETY: The SDK allocates queue storage for the configured count of fixed-size blocks.
    unsafe { xQueueCreateWithCaps(n, size, caps) }
}
pub(super) fn binary() -> Handle {
    // SAFETY: A binary semaphore uses one slot, zero item bytes and the SDK binary semaphore queue type.
    unsafe { xQueueGenericCreate(1, 0, 3) }
}
pub(super) fn mutex() -> Handle {
    // SAFETY: The mutex queue type creates a lifecycle lock owned by the audio subsystem.
    unsafe { xQueueCreateMutex(1) }
}
pub(super) fn take(h: Handle) {
    // SAFETY: The completion and lifecycle handles remain allocated during each blocking take.
    unsafe {
        xQueueSemaphoreTake(h, u32::MAX);
    }
}
pub(super) fn give(h: Handle) {
    send(h, ptr::null());
}
pub(super) fn send(h: Handle, data: *const c_void) -> bool {
    // SAFETY: The queue copies one live block. Null data is used only to give zero-byte semaphores.
    unsafe { xQueueGenericSend(h, data, 0, 0) == 1 }
}
pub(super) fn delete_queue(h: Handle) {
    // SAFETY: The retired block queue came from xQueueCreateWithCaps and is no longer in use.
    unsafe { vQueueDeleteWithCaps(h) }
}
pub(super) fn delete_task() {
    // SAFETY: Null selects this worker created with the matching capability-aware task API.
    unsafe { vTaskDeleteWithCaps(ptr::null_mut()) }
}
pub(super) fn delete_sem(h: Handle) {
    // SAFETY: The retired semaphore is an ordinary SDK queue removed from its ownership slot.
    unsafe { vQueueDelete(h) }
}
pub(super) fn spawn(f: Entry, cfg: Config, out: *mut Handle, caps: u32) -> bool {
    // SAFETY: The worker ignores its null argument and startup supplies a static writable task slot.
    unsafe {
        xTaskCreatePinnedToCoreWithCaps(
            f,
            c"game_audio".as_ptr(),
            cfg.stack,
            ptr::null_mut(),
            cfg.priority,
            out,
            cfg.core,
            caps,
        ) == 1
    }
}
pub(super) fn notify(h: Handle) {
    // SAFETY: Shutdown pins this task until notification completes. The prior value output is optional.
    unsafe {
        xTaskGenericNotify(h, 0, 0, 2, ptr::null_mut());
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_wait() {
    // SAFETY: The running worker owns notification index zero and waits with no state lock held.
    unsafe {
        ulTaskGenericNotifyTake(0, 1, u32::MAX);
    }
}
