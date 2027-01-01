//! Take a battery snapshot under CORE. A failed SD write retains that
//! independent copy until a successful retry or a newer dirty snapshot.
use super::{
    CORE, CURRENT, Handle, Mutex, c_char, esp_timer_get_time, game_storage_save,
    gb_emulator_save_clean, gb_emulator_save_copy, gb_emulator_save_dirty, heap_caps_free, notify,
    ptr, vTaskDelay, wait, xTaskCreatePinnedToCore,
};
pub(super) static LOCK: Mutex = Mutex::empty();
pub(super) static mut WORKER: Handle = ptr::null_mut();
pub(super) static mut BATTERY: usize = 0;
pub(super) static mut BUFFER: *mut u8 = ptr::null_mut();
pub(super) static mut CAPACITY: usize = 0;
pub(super) static mut PENDING: bool = false;
pub(super) static mut ISSUED: u32 = 0;
static mut COMPLETED: u32 = 0;
static mut REQUESTED: bool = false;
static mut RESULT: i32 = 0;

pub(super) fn claim() -> Option<u32> {
    // SAFETY: LOCK serializes claiming the requested sequence with issue and complete.
    LOCK.with(|| unsafe {
        if REQUESTED {
            REQUESTED = false;
            Some(ISSUED)
        } else {
            None
        }
    })
}
pub(super) fn process() -> i32 {
    // SAFETY: The writer owns BUFFER until drained, checks capacity and holds CORE for the snapshot.
    unsafe {
        if BATTERY != 0 {
            if BUFFER.is_null() || CAPACITY != BATTERY {
                return 0x103;
            }
            let copied = CORE.with(|| {
                if !gb_emulator_save_dirty() {
                    return true;
                }
                if !gb_emulator_save_copy(BUFFER, BATTERY) {
                    return false;
                }
                gb_emulator_save_clean();
                PENDING = true;
                true
            });
            if !copied {
                return -1;
            }
        }
        if !PENDING {
            return 0;
        }
        let started = esp_timer_get_time();
        let result = game_storage_save(&raw const CURRENT, BUFFER, CAPACITY);
        if result == 0 {
            PENDING = false
        } else {
            log!(b'E', c"SAVE_FAILED: retaining snapshot for retry");
        }
        log!(
            b'I',
            c"SAVE_ASYNC,result,%d,bytes,%zu,elapsed_us,%lld",
            result,
            CAPACITY,
            esp_timer_get_time() - started
        );
        result
    }
}
pub(super) fn complete(sequence: u32, result: i32) {
    // SAFETY: LOCK publishes the result and completion sequence together to waiting callers.
    LOCK.with(|| unsafe {
        RESULT = result;
        COMPLETED = sequence;
    })
}
extern "C" fn run(_: Handle) {
    loop {
        if !wait() {
            return;
        }
        // Coalesced requests can leave a stale wakeup after a cartridge switch.
        if let Some(sequence) = claim() {
            complete(sequence, process());
        }
    }
}
pub(super) fn start() -> bool {
    LOCK.init()
        // SAFETY: Startup creates one worker with static name, ignored argument and dedicated handle slot.
        && unsafe {
            xTaskCreatePinnedToCore(
                run,
                c"game_save".as_ptr(),
                4096,
                ptr::null_mut(),
                1,
                &raw mut WORKER,
                i32::MAX,
            )
        } == 1
}
pub(super) unsafe fn configure(buffer: *mut u8, size: usize) {
    // SAFETY: The previous buffer is owned and idle, and the caller transfers the new allocation.
    unsafe {
        if !BUFFER.is_null() {
            heap_caps_free(BUFFER.cast())
        }
        BUFFER = buffer;
        CAPACITY = size;
        PENDING = false;
    }
}
pub(super) fn finished(sequence: u32) -> Option<bool> {
    // SAFETY: LOCK ensures the result corresponds to the observed completion sequence.
    LOCK.with(|| unsafe { ((COMPLETED.wrapping_sub(sequence) as i32) >= 0).then_some(RESULT == 0) })
}
#[unsafe(no_mangle)]
pub extern "C" fn game_session_save_idle() -> bool {
    // SAFETY: The writer and requester update both counters under LOCK.
    !LOCK.ready() || LOCK.with(|| unsafe { COMPLETED == ISSUED })
}
pub(super) fn issue() -> u32 {
    // SAFETY: LOCK serializes sequence allocation and publication of the request.
    LOCK.with(|| unsafe {
        ISSUED = ISSUED.wrapping_add(1);
        REQUESTED = true;
        ISSUED
    })
}
pub(super) fn request(block: bool) -> bool {
    if !LOCK.ready() {
        return false;
    }
    // SAFETY: The application starts the permanent save worker before issuing any requests.
    let worker = unsafe { WORKER };
    if worker.is_null() {
        return false;
    }
    let sequence = issue();
    notify(worker);
    if !block {
        return true;
    }
    loop {
        if let Some(success) = finished(sequence) {
            return success;
        }
        // SAFETY: The requester yields in task context after releasing the result lock.
        unsafe { vTaskDelay(1) }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_game_persist() -> bool {
    request(true)
}
