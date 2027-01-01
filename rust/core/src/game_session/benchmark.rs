//! Opt-in physical benchmark. Never invoked by the normal player.
use super::{
    AtomicU32, CORE, Critical, DIRTY, PSRAM, READY, ROM, SIZE, SeqCst, c_char, esp_timer_get_time,
    game_session_play, game_session_resume_after_anki, game_session_suspend_for_anki,
    gb_emulator_init, gb_emulator_shutdown, heap_caps_free, heap_caps_malloc, ptr, saves,
    screen_close, screen_failed,
};
static UNTIL: Critical<i64> = Critical::new(0);
static FRAME: AtomicU32 = AtomicU32::new(0);
pub(super) fn buttons() -> Option<u8> {
    if UNTIL.with(|d| *d) == 0 {
        return None;
    }
    Some(match FRAME.fetch_add(1, SeqCst) % 240 {
        0..10 => 8,
        10..20 => 1,
        20..80 => 16,
        80..140 => 128,
        140..200 => 32,
        _ => 64,
    })
}
pub(super) fn reason() -> Option<u32> {
    let deadline = UNTIL.with(|d| *d);
    (deadline != 0).then(|| u32::from(esp_timer_get_time() >= deadline))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn game_session_physical_benchmark(
    input: *const u8,
    size: usize,
    duration: u32,
) -> bool {
    // SAFETY: The benchmark borrows size ROM bytes, duplicates them in PSRAM and tears down after playback.
    unsafe {
        if !screen_close() {
            return false;
        }
        let rom = heap_caps_malloc(size, PSRAM).cast::<u8>();
        if rom.is_null() {
            return false;
        }
        ptr::copy_nonoverlapping(input, rom, size);
        if !CORE.with(|| gb_emulator_init(rom, size)) {
            heap_caps_free(rom.cast());
            return false;
        }
        saves::BATTERY = 0;
        FRAME.store(0, SeqCst);
        let deadline = esp_timer_get_time() + i64::from(duration) * 1_000_000;
        UNTIL.with(|d| *d = deadline);
        let reason = game_session_play();
        UNTIL.with(|d| *d = 0);
        ROM = rom;
        SIZE = size;
        READY.store(true, SeqCst);
        DIRTY.store(false, SeqCst);
        let parked = game_session_suspend_for_anki();
        game_session_resume_after_anki();
        let ok = parked && READY.load(SeqCst);
        log!(b'I', c"GAME_SUSPEND_RESTORE %d", i32::from(ok));
        READY.store(false, SeqCst);
        ROM = ptr::null_mut();
        SIZE = 0;
        gb_emulator_shutdown();
        heap_caps_free(rom.cast());
        DIRTY.store(false, SeqCst);
        ok && reason == 1 && !screen_failed()
    }
}
