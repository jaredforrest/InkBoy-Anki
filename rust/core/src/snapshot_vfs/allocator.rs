use super::{c_int, c_void, ptr};
const CAPS: u32 = (1 << 10) | (1 << 2);
unsafe extern "C" {
    fn heap_caps_malloc(size: usize, caps: u32) -> *mut c_void;
    fn heap_caps_realloc(memory: *mut c_void, size: usize, caps: u32) -> *mut c_void;
    fn heap_caps_get_allocated_size(memory: *mut c_void) -> usize;
    fn free(memory: *mut c_void);
    fn sqlite3_config(operation: c_int, ...) -> c_int;
}
#[repr(C)]
struct Methods {
    alloc: unsafe extern "C" fn(c_int) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    realloc: unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_void,
    size: unsafe extern "C" fn(*mut c_void) -> c_int,
    round: unsafe extern "C" fn(c_int) -> c_int,
    init: unsafe extern "C" fn(*mut c_void) -> c_int,
    shutdown: unsafe extern "C" fn(*mut c_void),
    data: *mut c_void,
}
crate::target_abi::layout!(Methods, SQLITE3_MEM_METHODS_SIZE, SQLITE3_MEM_METHODS_ALIGN,
    alloc => SQLITE3_MEM_METHODS_xMalloc,
    free => SQLITE3_MEM_METHODS_xFree,
    realloc => SQLITE3_MEM_METHODS_xRealloc,
    size => SQLITE3_MEM_METHODS_xSize,
    round => SQLITE3_MEM_METHODS_xRoundup,
    init => SQLITE3_MEM_METHODS_xInit,
    shutdown => SQLITE3_MEM_METHODS_xShutdown,
    data => SQLITE3_MEM_METHODS_pAppData,
);
unsafe extern "C" fn alloc(size: c_int) -> *mut c_void {
    if size > 0 {
        // SAFETY: This positive byte count fits usize and CAPS requests byte-addressable external memory.
        unsafe { heap_caps_malloc(size as usize, CAPS) }
    } else {
        ptr::null_mut()
    }
}
unsafe extern "C" fn release(memory: *mut c_void) {
    // SAFETY: SQLite returns an allocation from the ESP-IDF heap, which integrates with free.
    unsafe {
        free(memory);
    }
}
unsafe extern "C" fn realloc(memory: *mut c_void, size: c_int) -> *mut c_void {
    if size > 0 {
        // SAFETY: SQLite supplies its owned heap block or null, and the new size is positive.
        unsafe { heap_caps_realloc(memory, size as usize, CAPS) }
    } else {
        ptr::null_mut()
    }
}
unsafe extern "C" fn size(memory: *mut c_void) -> c_int {
    if memory.is_null() {
        0
    } else {
        // SAFETY: A non-null block belongs to this heap and remains allocated during the size query.
        (unsafe { heap_caps_get_allocated_size(memory) }) as c_int
    }
}
unsafe extern "C" fn round(size: c_int) -> c_int {
    if size > 0 && size < c_int::MAX - 7 {
        (size + 7) & !7
    } else {
        0
    }
}
unsafe extern "C" fn init(_: *mut c_void) -> c_int {
    0
}
unsafe extern "C" fn shutdown(_: *mut c_void) {}
use core::sync::atomic::{AtomicBool, Ordering};
static CONFIGURED: AtomicBool = AtomicBool::new(false);
pub unsafe fn configure() -> c_int {
    // The firmware initializes SQLite on its single review task.
    if CONFIGURED.load(Ordering::Acquire) {
        return 0;
    }
    let mut methods = Methods {
        alloc,
        free: release,
        realloc,
        size,
        round,
        init,
        shutdown,
        data: ptr::null_mut(),
    };
    // SAFETY: SQLITE_CONFIG_MALLOC copies the layout-checked table during single-task initialization.
    let status = unsafe { sqlite3_config(4, &mut methods as *mut Methods) };
    if status == 0 {
        CONFIGURED.store(true, Ordering::Release);
    }
    status
}
