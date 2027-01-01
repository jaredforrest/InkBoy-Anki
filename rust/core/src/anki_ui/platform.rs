use crate::{
    display_config::{DisplayConfig, display_config_get, display_config_set},
    local_config::LocalConfig,
    sync_client::{Client, anki_refresh_collection},
    target_abi::sdk::{DISPLAY_DITHERED, MALLOC_CAP_8BIT, MALLOC_CAP_SPIRAM},
    transport_policy::esp::{Context, anki_esp_transport},
};
use core::{
    ffi::{c_char, c_void},
    mem::MaybeUninit,
};
pub(crate) mod time;
#[repr(C)]
struct Hooks {
    allocate: unsafe extern "C" fn(usize) -> *mut c_void,
    release: unsafe extern "C" fn(*mut c_void),
}
unsafe extern "C" {
    fn esp_fill_random(buf: *mut c_void, n: usize);
    fn esp_log_write(level: i32, tag: *const c_char, format: *const c_char, ...);
    fn setenv(name: *const c_char, value: *const c_char, overwrite: i32) -> i32;
    fn tzset();
    fn heap_caps_malloc(size: usize, caps: u32) -> *mut c_void;
    fn malloc(size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
    fn cJSON_InitHooks(hooks: *mut Hooks);
}
unsafe extern "C" fn allocate(size: usize) -> *mut c_void {
    // SAFETY: cJSON requests a byte count. ESP-IDF returns byte-addressable PSRAM or null.
    let external = unsafe { heap_caps_malloc(size, (MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT) as u32) };
    if external.is_null() {
        // SAFETY: the fallback requests the same byte count and uses the same free hook.
        unsafe { malloc(size) }
    } else {
        external
    }
}
static mut PRIOR: MaybeUninit<DisplayConfig> = MaybeUninit::uninit();
#[unsafe(no_mangle)]
unsafe extern "C" fn inkboy_anki_prepare_hardware(cfg: *const LocalConfig) {
    // SAFETY: the setup parser terminated timezone. setenv copies it before
    // tzset. The foreground task installs hooks before any review and
    // saves a complete display snapshot before changing the active mode.
    unsafe {
        setenv(c"TZ".as_ptr(), (*cfg).timezone.as_ptr(), 1);
        tzset();
        install_json_allocator();
        let mut config = display_config_get();
        PRIOR = MaybeUninit::new(config);
        config.mode = DISPLAY_DITHERED as u32;
        display_config_set(&config);
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_anki_restore_hardware() {
    // SAFETY: prepare initialized PRIOR on this same task. The setter copies its display snapshot.
    unsafe {
        display_config_set((&raw const PRIOR).cast());
    }
}
pub(crate) fn session() -> [u8; 33] {
    let mut words = [0u32; 4];
    // SAFETY: words is exclusive and size_of_val gives the full extent in bytes.
    unsafe {
        esp_fill_random(words.as_mut_ptr().cast(), size_of_val(&words));
    }
    let mut id = [0; 33];
    for (chunk, n) in id.chunks_exact_mut(8).zip(words) {
        for (i, b) in chunk.iter_mut().enumerate() {
            *b = b"0123456789abcdef"[((n >> (28 - 4 * i)) & 15) as usize];
        }
    }
    id
}
#[unsafe(no_mangle)]
unsafe extern "C" fn inkboy_anki_refresh(key: *const c_char, uploaded: *mut u32) -> bool {
    let session = session();
    let mut context = Context::direct();
    // SAFETY: the session buffer has 32 hex digits plus NUL. The helper
    // borrows the checked key and initialized upload count, and owns its
    // transport until refresh returns. The %d/%u arguments are i32/u32.
    unsafe {
        let mut client = Client {
            transport: anki_esp_transport(&mut context),
            key,
            session: session.as_ptr().cast(),
        };
        let ok = anki_refresh_collection(
            &mut client,
            crate::sync_client::RefreshPaths {
                snapshot: c"/sdcard/inkboy/collection.anki2".as_ptr(),
                journal: c"/sdcard/inkboy/reviews.log".as_ptr(),
                temporary: c"/sdcard/inkboy/collection.new".as_ptr(),
                backup: c"/sdcard/inkboy/collection.previous".as_ptr(),
            },
            uploaded,
        );
        esp_log_write(
            3,
            c"anki-local".as_ptr(),
            c"Direct sync complete: %d, reviews: %u\n".as_ptr(),
            i32::from(ok),
            *uploaded,
        );
        ok
    }
}

pub(crate) unsafe fn install_json_allocator() {
    // SAFETY: the hook installer copies these function pointers before parsing.
    // ESP-IDF free accepts both heap_caps_malloc and ordinary malloc allocations.
    unsafe {
        cJSON_InitHooks(&mut Hooks {
            allocate,
            release: free,
        });
    }
}
