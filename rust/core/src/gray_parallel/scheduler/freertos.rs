use super::{Config, Context, Worker, run};
use crate::target_abi::sdk;
use core::{
    ffi::{CStr, c_char, c_void},
    ptr,
};
type Handle = *mut c_void;
pub(super) const ACTIVE: bool = true;
const INTERNAL_8BIT: u32 = (sdk::MALLOC_CAP_INTERNAL | sdk::MALLOC_CAP_8BIT) as u32;
pub(super) struct State {
    start: Handle,
    done: Handle,
    task: Handle,
}
unsafe extern "C" {
    fn heap_caps_calloc(count: usize, size: usize, caps: u32) -> Handle;
    fn heap_caps_free(memory: Handle);
    fn xTaskCreatePinnedToCore(
        entry: unsafe extern "C" fn(Handle),
        name: *const c_char,
        stack: u32,
        arg: Handle,
        priority: u32,
        out: *mut Handle,
        core: i32,
    ) -> i32;
    fn vTaskDelete(task: Handle);
    fn uxTaskPriorityGet(task: Handle) -> u32;
    fn xQueueGenericCreate(length: u32, item_size: u32, kind: u8) -> Handle;
    fn vQueueDelete(queue: Handle);
    fn xQueueGenericSend(queue: Handle, data: *const c_void, wait: u32, position: i32) -> i32;
    fn xQueueSemaphoreTake(queue: Handle, wait: u32) -> i32;
}

unsafe fn take(queue: Handle) {
    unsafe { while xQueueSemaphoreTake(queue, u32::MAX) != 1 {} }
}
unsafe fn give(queue: Handle) {
    unsafe {
        assert_eq!(xQueueGenericSend(queue, ptr::null(), 0, 0), 1);
    }
}
unsafe extern "C" fn worker(arg: Handle) {
    let w = arg.cast::<Worker>();
    loop {
        unsafe {
            take((*w).state.start);
            run(w);
            give((*w).state.done);
        }
    }
}

unsafe fn create(w: *mut Worker, name: &CStr, stack: u32, priority: u32, core: i32) -> bool {
    // ESP-IDF xSemaphoreCreateBinary uses one zero-byte queue item, type 3.
    unsafe {
        (*w).state.start = xQueueGenericCreate(1, 0, 3);
        (*w).state.done = xQueueGenericCreate(1, 0, 3);
        if !(*w).state.start.is_null()
            && !(*w).state.done.is_null()
            && xTaskCreatePinnedToCore(
                worker,
                name.as_ptr(),
                stack,
                w.cast(),
                priority,
                &raw mut (*w).state.task,
                core,
            ) == 1
        {
            return true;
        }
        delete(w);
    }
    false
}
unsafe fn delete(w: *mut Worker) {
    unsafe {
        if !(*w).state.task.is_null() {
            vTaskDelete((*w).state.task);
        }
        for queue in [(*w).state.start, (*w).state.done] {
            if !queue.is_null() {
                vQueueDelete(queue);
            }
        }
        (*w).state = core::mem::zeroed();
    }
}

pub(super) unsafe fn allocate() -> *mut Context {
    unsafe { heap_caps_calloc(1, size_of::<Context>(), INTERNAL_8BIT).cast() }
}
pub(super) unsafe fn free(ctx: *mut Context) {
    unsafe {
        delete(&raw mut (*ctx).first);
        delete(&raw mut (*ctx).second);
        heap_caps_free(ctx.cast());
    }
}
pub(super) unsafe fn start(ctx: *mut Context, c: Config) -> bool {
    unsafe {
        if !create(
            &raw mut (*ctx).second,
            c"gray_parallel",
            c.stack_bytes,
            c.split_priority,
            c.split_core,
        ) {
            return false;
        }
        // The second worker alone is sufficient for synchronous dispatch.
        create(
            &raw mut (*ctx).first,
            c"gray_complete",
            c.stack_bytes,
            c.complete_priority,
            c.complete_core,
        );
    }
    true
}
pub(super) unsafe fn can_complete(ctx: *mut Context, c: Config) -> bool {
    unsafe {
        !(*ctx).first.state.task.is_null()
            && uxTaskPriorityGet(ptr::null_mut()) > c.complete_priority
    }
}
pub(super) unsafe fn wake(w: *mut Worker) {
    unsafe { give((*w).state.start) }
}
pub(super) unsafe fn join(w: *mut Worker) {
    unsafe { take((*w).state.done) }
}
