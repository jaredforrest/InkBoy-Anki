#[cfg(not(target_arch = "xtensa"))]
use super::AtomicBool;
use super::{
    AtomicPtr, AudioBlock, Config, Handle, SeqCst, c_char, c_void, config, inkboy_audio_worker, ptr,
};
#[cfg(not(target_arch = "xtensa"))]
mod host;
#[cfg(target_arch = "xtensa")]
mod target;
#[cfg(not(target_arch = "xtensa"))]
use host::{
    MEMORY, binary, delete_queue, delete_sem, delete_task, give, mutex, notify, queue, send, spawn,
    take,
};
#[cfg(target_arch = "xtensa")]
use target::{
    MEMORY, binary, delete_queue, delete_sem, delete_task, give, mutex, notify, queue, send, spawn,
    take,
};
type Entry = unsafe extern "C" fn(Handle);
type Slot = AtomicPtr<c_void>;
static TASK: Slot = Slot::new(ptr::null_mut());
static QUEUE: Slot = Slot::new(ptr::null_mut());
static DONE: Slot = Slot::new(ptr::null_mut());
static LOCK: Slot = Slot::new(ptr::null_mut());
unsafe extern "C" {
    fn vTaskDelay(ticks: u32);
    fn xTaskGetTickCount() -> u32;
    fn xQueueReceive(queue: Handle, item: Handle, wait: u32) -> i32;
}
#[unsafe(no_mangle)]
pub(super) extern "C" fn inkboy_audio_initialized() -> bool {
    inkboy_audio_queue_ready() || inkboy_audio_task_ready()
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_create() -> i32 {
    let cfg = config();
    for caps in MEMORY {
        let q = queue(cfg.blocks, size_of::<AudioBlock>() as u32, caps);
        if !q.is_null() {
            QUEUE.store(q, SeqCst);
            break;
        }
    }
    if !inkboy_audio_queue_ready() {
        return 0x101;
    }
    DONE.store(binary(), SeqCst);
    LOCK.store(mutex(), SeqCst);
    if DONE.load(SeqCst).is_null() || LOCK.load(SeqCst).is_null() {
        inkboy_audio_cleanup();
        return 0x101;
    }
    0
}
extern "C" fn worker(_: Handle) {
    inkboy_audio_worker();
    give(DONE.load(SeqCst));
    delete_task()
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_spawn() -> bool {
    let mut cfg = config();
    if cfg.core < 0 {
        cfg.core = i32::MAX
    }
    MEMORY
        .into_iter()
        .any(|caps| spawn(worker, cfg, TASK.as_ptr(), caps))
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_cleanup() {
    let queue = QUEUE.swap(ptr::null_mut(), SeqCst);
    if !queue.is_null() {
        delete_queue(queue)
    }
    TASK.store(ptr::null_mut(), SeqCst);
    for slot in [&DONE, &LOCK] {
        let h = slot.swap(ptr::null_mut(), SeqCst);
        if !h.is_null() {
            delete_sem(h)
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_queue_ready() -> bool {
    !QUEUE.load(SeqCst).is_null()
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_task_ready() -> bool {
    !TASK.load(SeqCst).is_null()
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_receive(block: *mut AudioBlock) -> bool {
    let h = QUEUE.load(SeqCst);
    // SAFETY: The caller supplies an exclusive AudioBlock matching the queue item size until receive returns.
    !h.is_null() && unsafe { xQueueReceive(h, block.cast(), 0) == 1 }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_send(block: *const AudioBlock) -> bool {
    let h = QUEUE.load(SeqCst);
    !h.is_null() && send(h, block.cast())
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_notify() {
    let h = TASK.load(SeqCst);
    if !h.is_null() {
        notify(h)
    }
}
#[unsafe(no_mangle)]
pub(crate) extern "C" fn inkboy_audio_delay(ticks: u32) {
    // SAFETY: The caller is a schedulable task outside the audio critical section.
    unsafe { vTaskDelay(ticks) }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_ticks() -> u32 {
    // SAFETY: The scheduler is running when the audio worker reads the tick count.
    unsafe { xTaskGetTickCount() }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_lifecycle_take() {
    take(LOCK.load(SeqCst))
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_lifecycle_give() {
    give(LOCK.load(SeqCst))
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_audio_join() {
    if inkboy_audio_task_ready() {
        take(DONE.load(SeqCst))
    }
}
