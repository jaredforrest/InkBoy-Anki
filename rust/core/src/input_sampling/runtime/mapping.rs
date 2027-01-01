use super::{
    AtomicU32, PINS, SeqCst, c_char, c_void, controller_raw, down, inkboy_input_delay,
    input_clear_events, input_connected, input_hardware_event,
};
use crate::{
    exclusive::Critical,
    input_mapping::{inkboy_mapping_valid, input_calibrate},
};
static MAP: Critical<[u8; 8]> = Critical::new([0; 8]);
static SETTINGS: AtomicU32 = AtomicU32::new(0);
unsafe extern "C" {
    fn nvs_get_blob(handle: u32, key: *const c_char, data: *mut c_void, size: *mut usize) -> i32;
    fn nvs_set_blob(handle: u32, key: *const c_char, data: *const c_void, size: usize) -> i32;
    fn nvs_commit(handle: u32) -> i32;
    fn screen_service() -> i32;
}
#[unsafe(no_mangle)]
extern "C" fn input_buttons() -> u8 {
    let raw = raw_buttons();
    MAP.with(|map| {
        map.iter().enumerate().fold(0, |bits, (index, mask)| {
            bits | (u8::from(raw & mask != 0) << index)
        })
    })
}
fn raw_buttons() -> u8 {
    // SAFETY: The controller returns button bits by value and accepts disconnected reads.
    unsafe { controller_raw() }
}
fn held() -> bool {
    raw_buttons() != 0 || down(PINS[0]) || down(PINS[1])
}
#[unsafe(no_mangle)]
extern "C" fn input_wait_release() {
    while held() {
        inkboy_input_delay(20)
    }
    inkboy_input_delay(40);
    input_clear_events()
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_input_mapping_release() -> bool {
    while held() {
        // SAFETY: The foreground calibration loop services its own screen outside the sampler task.
        if !input_connected() || input_hardware_event() >= 4 || unsafe { screen_service() < 0 } {
            return false;
        }
        inkboy_input_delay(10)
    }
    true
}
#[unsafe(no_mangle)]
extern "C" fn input_mapping_valid() -> bool {
    // SAFETY: MAP holds all eight bytes exclusively for the duration of the validity check.
    MAP.with(|map| unsafe { inkboy_mapping_valid(map) })
}
#[unsafe(no_mangle)]
extern "C" fn input_load_mapping(handle: u32) {
    SETTINGS.store(handle, SeqCst);
    let mut map = [0; 8];
    let mut size = 8;
    // SAFETY: The NVS key is static and size advertises exactly the available writable bytes.
    let err = unsafe {
        nvs_get_blob(
            handle,
            c"buttons".as_ptr(),
            map.as_mut_ptr().cast(),
            &mut size,
        )
    };
    // SAFETY: A successful full-size read leaves all eight mapping bytes available to the validator.
    if err != 0 || size != 8 || !unsafe { inkboy_mapping_valid(&map) } {
        map = [0x40, 0x20, 0x10, 0x80, 8, 2, 4, 1];
        log!(
            b'I',
            c"player",
            c"PLAYER_MAPPING: using the published controller wiring"
        );
    }
    MAP.with(|current| *current = map);
}
/// # Safety
/// candidate must point to eight initialized button bytes for the entire NVS transaction.
#[unsafe(no_mangle)]
unsafe extern "C" fn inkboy_input_commit_mapping(candidate: *const [u8; 8]) -> bool {
    let handle = SETTINGS.load(SeqCst);
    let key = c"buttons".as_ptr();
    // SAFETY: The caller lends eight bytes, both NVS writes copy synchronously and the key is static.
    unsafe {
        if nvs_set_blob(handle, key, candidate.cast(), 8) != 0 || nvs_commit(handle) != 0 {
            let old = MAP.with(|map| *map);
            nvs_set_blob(handle, key, old.as_ptr().cast(), 8);
            nvs_commit(handle);
            return false;
        }
        MAP.with(|map| *map = *candidate);
    }
    log!(b'I', c"player", c"MAP_SAVED");
    true
}
#[unsafe(no_mangle)]
extern "C" fn input_remap() {
    let old = MAP.with(|map| *map);
    if !input_calibrate() {
        MAP.with(|map| *map = old);
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_input_log_wait(step: u32, name: *const c_char) {
    log!(b'I', c"player", c"MAP_WAIT,step,%u,control,%s", step, name);
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_input_log_button(name: *const c_char, raw: u8) {
    log!(
        b'I',
        c"player",
        c"MAP_BUTTON,control,%s,raw,%02x",
        name,
        raw as u32
    );
}
