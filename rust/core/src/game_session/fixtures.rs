//! Host-only observation points for the single-threaded RTOS simulator.
use super::{
    COMPLETED, CORE, CRC, CURRENT, DIRTY, PAUSED, PSRAM, READY, ROM, Recovery, SIZE, SeqCst,
    c_void, heap_caps_malloc, latest_frame_publish, ptr, saves, selection, video,
};
pub static mut TUNING: Option<Recovery> = None;
pub static mut LAUNCHES: u32 = 0;
pub use super::saves::{game_session_save_idle, inkboy_game_persist};

pub fn paused() -> bool {
    PAUSED.load(SeqCst)
}
pub fn next_image(deadline: i64, now: i64) -> i64 {
    video::next_image(deadline, now)
}
pub fn choose_start() -> bool {
    selection::choose()
}
pub fn setup(size: usize) {
    assert!(CORE.init());
    PAUSED.store(true, SeqCst);
    // SAFETY: The single-threaded fixture resets counters and storage metadata before running the writer.
    unsafe {
        saves::BATTERY = size;
        saves::ISSUED = 0;
        DIRTY.store(false, SeqCst);
        TUNING = None;
        LAUNCHES = 0;
    }
}
pub fn start_writer() -> bool {
    saves::start()
}
pub fn issued() -> u32 {
    // SAFETY: The host simulator advances the writer only between fixture queries.
    unsafe { saves::ISSUED }
}
pub fn seed_writer() {
    setup(4);
    assert!(saves::LOCK.init());
    // SAFETY: Eight bytes including the terminator fit the separate current game name array.
    unsafe { ptr::copy_nonoverlapping(c"test.gb".as_ptr(), (&raw mut CURRENT).cast(), 8) }
}
pub fn request() -> bool {
    saves::request(false)
}
pub fn issue() -> u32 {
    saves::issue()
}
pub fn claim() -> Option<u32> {
    saves::claim()
}
pub fn complete(sequence: u32) {
    saves::complete(sequence, 0)
}
pub fn finished(sequence: u32) -> Option<bool> {
    saves::finished(sequence)
}
pub fn process() -> i32 {
    saves::process()
}
pub fn pending() -> bool {
    // SAFETY: No simulated save is running during the pending-state query.
    unsafe { saves::PENDING }
}
pub fn cartridge() -> (*mut u8, usize, u32) {
    // SAFETY: The host test observes cartridge metadata between simulated task steps.
    unsafe { (ROM, SIZE, CRC) }
}
pub fn writer() -> (*mut u8, usize, usize) {
    // SAFETY: The simulator is idle and this snapshot does not dereference the writer buffer.
    unsafe { (saves::BUFFER, saves::CAPACITY, saves::BATTERY) }
}
pub fn task() -> *mut c_void {
    // SAFETY: The host scheduler cannot replace the worker during this handle query.
    unsafe { saves::WORKER }
}
pub fn clear_ready() {
    READY.store(false, SeqCst)
}
/// # Safety
/// The simulated task must be idle and the buffer must hold four bytes
/// until replaced. Null is allowed to simulate allocation failure.
pub unsafe fn set_buffer(buffer: *mut u8) {
    // SAFETY: The fixture contract provides an idle writer and four writable bytes or a null fault.
    unsafe {
        saves::BUFFER = buffer;
        saves::CAPACITY = 4
    }
}
pub fn configure() {
    // SAFETY: The idle fixture transfers the four-byte allocation or null failure to the writer.
    unsafe { saves::configure(heap_caps_malloc(4, PSRAM).cast(), 4) }
}
/// # Safety
/// The caller supplies one complete packed emulator image.
pub unsafe fn publish(pixels: *const u8) {
    // SAFETY: The caller lends one packed frame and the single-threaded fixture is the sole producer.
    unsafe { latest_frame_publish(&raw mut COMPLETED, pixels) }
}
