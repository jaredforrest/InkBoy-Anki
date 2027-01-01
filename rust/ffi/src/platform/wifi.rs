// Serialized reviewer lifecycle, with asynchronous ESP event callbacks.
use super::sdk::{
    CONFIG_FREERTOS_HZ, ESP_ERR_INVALID_STATE, ESP_ERR_NO_MEM, IP_EVENT_STA_GOT_IP, WIFI_DEFAULTS,
    WIFI_EVENT_STA_DISCONNECTED, WIFI_HOOKS_SIZE, WIFI_IF_STA,
    WIFI_INIT_wpa_crypto_funcs, WIFI_MODE_STA, WIFI_PASSWORD, WIFI_SSID, WIFI_STATION_SIZE, WIFI_STORAGE_RAM,
};
use core::{
    ffi::{CStr, c_char, c_void},
    ptr::{copy_nonoverlapping, null_mut},
    sync::atomic::{AtomicPtr, Ordering::SeqCst},
};
type Handle = *mut c_void;
type Base = *const c_char;
type Callback = extern "C" fn(Handle, Base, i32, Handle);
static EVENTS: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static NETIF: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
mod layout;
use layout::{Init, Station};
unsafe extern "C" {
    static WIFI_EVENT: Base;
    static IP_EVENT: Base;
    static mut g_wifi_osi_funcs: u8;
    static g_wifi_default_wpa_crypto_funcs: [u8; WIFI_HOOKS_SIZE];
    fn esp_netif_init() -> i32;
    fn esp_event_loop_create_default() -> i32;
    fn esp_netif_create_default_wifi_sta() -> Handle;
    fn esp_netif_destroy_default_wifi(net: Handle);
    fn esp_wifi_init(config: *const Init) -> i32;
    fn esp_wifi_deinit() -> i32;
    fn esp_wifi_disconnect() -> i32;
    fn esp_wifi_stop() -> i32;
    fn esp_wifi_start() -> i32;
    fn esp_wifi_set_mode(mode: u32) -> i32;
    fn esp_wifi_set_storage(storage: u32) -> i32;
    fn esp_wifi_set_config(interface: u32, cfg: *mut Station) -> i32;
    fn esp_event_handler_register(base: Base, id: i32, callback: Callback, arg: Handle) -> i32;
    fn esp_event_handler_unregister(base: Base, id: i32, callback: Callback) -> i32;
    fn xEventGroupCreate() -> Handle;
    fn xEventGroupWaitBits(group: Handle, mask: u32, clear: i32, all: i32, ticks: u32) -> u32;
    fn vEventGroupDelete(group: Handle);
    fn xEventGroupSetBits(group: Handle, mask: u32) -> u32;
    fn xEventGroupClearBits(group: Handle, mask: u32) -> u32;
    fn inkboy_wifi_disconnected();
    fn inkboy_wifi_connected();
    fn esp_err_to_name(code: i32) -> Base;
    fn esp_log_write(level: i32, tag: Base, fmt: Base, ...);
}
extern "C" fn event(_: Handle, base: Base, id: i32, _: Handle) {
    // SAFETY: The SDK supplies event base identities and IDs. Neither callback retains event data.
    unsafe {
        if base == WIFI_EVENT && id == WIFI_EVENT_STA_DISCONNECTED as i32 {
            inkboy_wifi_disconnected();
        } else if base == IP_EVENT && id == IP_EVENT_STA_GOT_IP as i32 {
            inkboy_wifi_connected();
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_wifi_cleanup() {
    // SAFETY: The connection owner unregisters callbacks before retiring the interface and event group.
    unsafe {
        esp_wifi_disconnect();
        esp_wifi_stop();
        esp_event_handler_unregister(WIFI_EVENT, -1, event);
        esp_event_handler_unregister(IP_EVENT, IP_EVENT_STA_GOT_IP as i32, event);
        let net = NETIF.swap(null_mut(), SeqCst);
        if !net.is_null() {
            esp_netif_destroy_default_wifi(net);
        }
        esp_wifi_deinit();
        let group = EVENTS.swap(null_mut(), SeqCst);
        if !group.is_null() {
            vEventGroupDelete(group);
        }
    }
}
fn initialize() -> Result<(), i32> {
    static mut NET: bool = false;
    static mut EVENT_LOOP: bool = false;
    // SAFETY: Only the session owner initializes these flags. The SDK layouts bound both hook writes.
    unsafe {
        if !NET {
            check(esp_netif_init())?;
            NET = true;
        }
        if !EVENT_LOOP {
            let err = esp_event_loop_create_default();
            if err != ESP_ERR_INVALID_STATE as i32 {
                check(err)?;
            }
            EVENT_LOOP = true;
        }
        let group = xEventGroupCreate();
        if group.is_null() {
            return Err(ESP_ERR_NO_MEM as i32);
        }
        EVENTS.store(group, SeqCst);
        let net = esp_netif_create_default_wifi_sta();
        if net.is_null() {
            return Err(ESP_ERR_NO_MEM as i32);
        }
        NETIF.store(net, SeqCst);
        let mut init = Init(WIFI_DEFAULTS);
        // Both fields use live SDK storage, never addresses from an unlinked object.
        init.0
            .as_mut_ptr()
            .cast::<*mut u8>()
            .write(&raw mut g_wifi_osi_funcs);
        copy_nonoverlapping(
            g_wifi_default_wpa_crypto_funcs.as_ptr(),
            init.0.as_mut_ptr().add(WIFI_INIT_wpa_crypto_funcs),
            WIFI_HOOKS_SIZE,
        );
        check(esp_wifi_init(&init))?;
        check(esp_event_handler_register(
            WIFI_EVENT,
            -1,
            event,
            null_mut(),
        ))?;
        check(esp_event_handler_register(
            IP_EVENT,
            IP_EVENT_STA_GOT_IP as i32,
            event,
            null_mut(),
        ))?;
        check(esp_wifi_set_mode(WIFI_MODE_STA as u32))?;
        check(esp_wifi_set_storage(WIFI_STORAGE_RAM as u32))
    }
}
fn check(code: i32) -> Result<(), i32> {
    if code == 0 { Ok(()) } else { Err(code) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn inkboy_wifi_prepare(ssid: Base, password: Base) -> i32 {
    if let Err(e) = initialize() {
        return e;
    }
    let mut cfg = Station([0; WIFI_STATION_SIZE]);
    // SAFETY: The caller verified the C strings fit the station fields. The driver copies cfg before erasure.
    unsafe {
        let name = CStr::from_ptr(ssid).to_bytes();
        let secret = CStr::from_ptr(password).to_bytes();
        cfg.0[WIFI_SSID..][..name.len()].copy_from_slice(name);
        cfg.0[WIFI_PASSWORD..][..secret.len()].copy_from_slice(secret);
        let err = esp_wifi_set_config(WIFI_IF_STA as u32, &mut cfg);
        for b in &mut cfg.0 {
            core::ptr::write_volatile(b, 0);
        }
        if err != 0 {
            return err;
        }
        esp_wifi_start()
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_wifi_set_connected(value: bool) {
    let group = EVENTS.load(SeqCst);
    if group.is_null() {
        return;
    }
    // SAFETY: Handlers are registered after group creation and removed before the session deletes it.
    unsafe {
        if value {
            xEventGroupSetBits(group, 1);
        } else {
            xEventGroupClearBits(group, 1);
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_wifi_wait() -> bool {
    // SAFETY: The connection task waits after successful initialization and before its own cleanup.
    unsafe {
        xEventGroupWaitBits(EVENTS.load(SeqCst), 1, 0, 1, 15 * CONFIG_FREERTOS_HZ as u32) & 1 != 0
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_wifi_log_start(error: i32) {
    // SAFETY: The start failure format takes a single static SDK error string.
    unsafe {
        esp_log_write(
            1,
            c"anki-wifi".as_ptr(),
            c"Wi-Fi start: %s\n".as_ptr(),
            esp_err_to_name(error),
        );
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_wifi_log_timeout() {
    // SAFETY: The timeout message is a terminated literal with no variadic conversions.
    unsafe {
        esp_log_write(
            2,
            c"anki-wifi".as_ptr(),
            c"Wi-Fi connection timed out\n".as_ptr(),
        );
    }
}
