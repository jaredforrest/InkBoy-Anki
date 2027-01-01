//! FreeRTOS macro equivalents on ESP-IDF and direct functions in host fakes.
use super::{AtomicPtr, Handle, SeqCst, c_char, c_void, ptr};
type Worker = unsafe extern "C" fn(Handle);
unsafe extern "C" {
    pub(super) fn xTaskCreatePinnedToCore(
        worker: Worker,
        name: *const c_char,
        stack: u32,
        arg: Handle,
        priority: u32,
        task: *mut Handle,
        core: i32,
    ) -> i32;
    #[cfg(target_arch = "xtensa")]
    pub(super) fn vTaskDelete(task: Handle);
    pub(super) fn xTaskGetCurrentTaskHandle() -> Handle;
    pub(super) fn uxTaskPriorityGet(task: Handle) -> u32;
    pub(super) fn vTaskPrioritySet(task: Handle, priority: u32);
    pub(super) fn vTaskDelay(ticks: u32);
}
#[cfg(target_arch = "xtensa")]
unsafe extern "C" {
    fn xQueueCreateMutex(kind: u8) -> Handle;
    fn xQueueSemaphoreTake(lock: Handle, delay: u32) -> i32;
    fn xQueueGenericSend(lock: Handle, data: *const c_void, delay: u32, position: i32) -> i32;
    fn xTaskGenericNotify(
        task: Handle,
        index: u32,
        value: u32,
        action: i32,
        previous: *mut u32,
    ) -> i32;
    fn ulTaskGenericNotifyTake(index: u32, clear: i32, wait: u32) -> u32;
}
#[cfg(not(target_arch = "xtensa"))]
unsafe extern "C" {
    fn xSemaphoreCreateMutex() -> Handle;
    fn xSemaphoreTake(lock: Handle, delay: u32) -> i32;
    fn xSemaphoreGive(lock: Handle) -> i32;
    fn xTaskNotifyGive(task: Handle) -> i32;
    fn ulTaskNotifyTake(clear: i32, wait: u32) -> u32;
}

pub(super) struct Mutex(AtomicPtr<c_void>);
impl Mutex {
    pub(super) const fn empty() -> Self {
        Self(AtomicPtr::new(ptr::null_mut()))
    }
    pub(super) fn ready(&self) -> bool {
        !self.0.load(SeqCst).is_null()
    }
    pub(super) fn init(&self) -> bool {
        #[cfg(target_arch = "xtensa")]
        // SAFETY: Queue type one creates a FreeRTOS mutex, checked for failure before use.
        let lock = unsafe { xQueueCreateMutex(1) };
        #[cfg(not(target_arch = "xtensa"))]
        // SAFETY: The fake scheduler returns a mutex handle or null, checked by initialization.
        let lock = unsafe { xSemaphoreCreateMutex() };
        self.0.store(lock, SeqCst);
        !lock.is_null()
    }
    pub(super) fn with<R>(&self, f: impl FnOnce() -> R) -> R {
        let lock = self.0.load(SeqCst);
        // SAFETY: Session mutexes live for the boot and only the acquiring task returns the empty queue item.
        unsafe {
            #[cfg(target_arch = "xtensa")]
            while xQueueSemaphoreTake(lock, u32::MAX) != 1 {}
            #[cfg(not(target_arch = "xtensa"))]
            assert_eq!(xSemaphoreTake(lock, u32::MAX), 1);
            let result = f();
            #[cfg(target_arch = "xtensa")]
            assert_eq!(xQueueGenericSend(lock, ptr::null(), 0, 0), 1);
            #[cfg(not(target_arch = "xtensa"))]
            assert_eq!(xSemaphoreGive(lock), 1);
            result
        }
    }
}
pub(super) fn notify(task: Handle) {
    // SAFETY: Callers retain a live worker and increment notification slot zero without requesting prior data.
    unsafe {
        #[cfg(target_arch = "xtensa")]
        xTaskGenericNotify(task, 0, 0, 2, ptr::null_mut());
        #[cfg(not(target_arch = "xtensa"))]
        xTaskNotifyGive(task);
    }
}
// Host tasks run synchronously until blocked. Poll instead of jumping across Rust frames.
pub(super) fn wait() -> bool {
    // SAFETY: Each worker consumes only its own notification, polling in the synchronous host scheduler.
    unsafe {
        #[cfg(target_arch = "xtensa")]
        {
            ulTaskGenericNotifyTake(0, 1, u32::MAX);
            true
        }
        #[cfg(not(target_arch = "xtensa"))]
        {
            ulTaskNotifyTake(1, 0) != 0
        }
    }
}
