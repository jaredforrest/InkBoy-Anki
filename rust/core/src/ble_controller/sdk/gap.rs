//! BLE-only scanning for the controller. The GAP task publishes a single
//! matching peripheral to the connection task, without retaining SDK pointers.
use super::{
    BLE_CONFIRM, BLE_REQ, BLE_adv_data_len, BLE_bda, BLE_ble_addr_type, BLE_ble_adv, BLE_rssi,
    BLE_scan_rsp_len, BLE_search_evt, BT_ALIGN, BT_DEFAULTS, BT_SIZE, ESP_ERR_NO_MEM,
    ESP_GAP_BLE_NC_REQ_EVT, ESP_GAP_BLE_SCAN_PARAM_SET_COMPLETE_EVT, ESP_GAP_BLE_SCAN_RESULT_EVT,
    ESP_GAP_BLE_SEC_REQ_EVT, ESP_HID_TRANSPORT_BLE, Handle, SeqCst, c_void, esp_err_to_name,
    esp_hidh_dev_open, esp_log_write, inkboy_ble_stopping, ptr,
};
use crate::exclusive::Critical;
use core::sync::atomic::AtomicPtr;
#[derive(Clone, Copy)]
struct Pad {
    address: [u8; 6],
    kind: u8,
    rssi: i32,
}
static FOUND: Critical<Option<Pad>> = Critical::new(None);
static READY: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
#[repr(C, align(4))]
struct Controller([u8; BT_SIZE]);
const _: () = assert!(BT_ALIGN <= 4);
#[repr(C)]
struct Params {
    active: u32,
    address: u32,
    policy: u32,
    interval: u16,
    window: u16,
    duplicate: u32,
}
unsafe extern "C" {
    fn esp_bt_controller_mem_release(mode: u32) -> i32;
    fn esp_bt_controller_init(config: *mut Controller) -> i32;
    fn esp_bt_controller_enable(mode: u32) -> i32;
    fn esp_bluedroid_init_with_cfg(cfg: *mut [bool; 2]) -> i32;
    fn esp_bluedroid_enable() -> i32;
    fn esp_ble_gap_register_callback(cb: extern "C" fn(usize, *const u8)) -> i32;
    fn esp_ble_gap_set_scan_params(params: *mut Params) -> i32;
    fn esp_ble_gap_start_scanning(seconds: u32) -> i32;
    fn esp_ble_confirm_reply(addr: *const u8, ok: bool) -> i32;
    fn esp_ble_gap_security_rsp(addr: *const u8, ok: bool) -> i32;
    fn xQueueGenericCreate(n: u32, size: u32, kind: u8) -> Handle;
    fn xQueueGenericSend(h: Handle, p: *const c_void, t: u32, position: i32) -> i32;
    fn xQueueSemaphoreTake(h: Handle, t: u32) -> i32;
}
fn signal() {
    unsafe {
        xQueueGenericSend(READY.load(SeqCst), ptr::null(), 0, 0);
    }
}
fn result(p: *const u8) {
    let search = unsafe { p.add(BLE_search_evt).cast::<u32>().read() };
    if search == 1 {
        return signal();
    }
    if search != 0 {
        return;
    }
    let len = unsafe { *p.add(BLE_adv_data_len) as usize + *p.add(BLE_scan_rsp_len) as usize };
    if len > 62 {
        return;
    }
    let data = unsafe { core::slice::from_raw_parts(p.add(BLE_ble_adv), len) };
    if !crate::advert::gamepad(data) {
        return;
    }
    let pad = unsafe {
        Pad {
            address: p.add(BLE_bda).cast::<[u8; 6]>().read(),
            kind: p.add(BLE_ble_addr_type).cast::<u32>().read() as u8,
            rssi: p.add(BLE_rssi).cast::<i32>().read(),
        }
    };
    FOUND.with(|slot| *slot = Some(pad));
}
extern "C" fn event(id: usize, p: *const u8) {
    match id {
        ESP_GAP_BLE_SCAN_PARAM_SET_COMPLETE_EVT => signal(),
        ESP_GAP_BLE_SCAN_RESULT_EVT => result(p),
        ESP_GAP_BLE_NC_REQ_EVT => unsafe {
            esp_ble_confirm_reply(p.add(BLE_CONFIRM), true);
        },
        ESP_GAP_BLE_SEC_REQ_EVT => unsafe {
            esp_ble_gap_security_rsp(p.add(BLE_REQ), true);
        },
        _ => {}
    }
}
pub(super) fn init() -> i32 {
    if !READY.load(SeqCst).is_null() {
        return -1;
    }
    let h = unsafe { xQueueGenericCreate(1, 0, 3) };
    if h.is_null() {
        return ESP_ERR_NO_MEM as i32;
    }
    READY.store(h, SeqCst);
    let mut controller = Controller(BT_DEFAULTS);
    let mut cfg = [false, false];
    unsafe {
        let err = esp_bt_controller_mem_release(2);
        if err != 0 {
            return err;
        }
        let err = esp_bt_controller_init(&mut controller);
        if err != 0 {
            return err;
        }
        let err = esp_bt_controller_enable(1);
        if err != 0 {
            return err;
        }
        let err = esp_bluedroid_init_with_cfg(&mut cfg);
        if err != 0 {
            return err;
        }
        let err = esp_bluedroid_enable();
        if err != 0 {
            return err;
        }
        esp_ble_gap_register_callback(event)
    }
}
fn scan() -> Result<Option<Pad>, i32> {
    let mut params = Params {
        active: 1,
        address: 0,
        policy: 0,
        // GAP uses 625 microsecond units. Scan 30 ms out of every 50 ms.
        interval: 50_000 / 625,
        window: 30_000 / 625,
        duplicate: 1,
    };
    let h = READY.load(SeqCst);
    FOUND.with(|slot| *slot = None);
    unsafe {
        let err = esp_ble_gap_set_scan_params(&mut params);
        if err != 0 {
            return Err(err);
        }
        xQueueSemaphoreTake(h, u32::MAX);
        let err = esp_ble_gap_start_scanning(3);
        if err != 0 {
            return Err(err);
        }
        xQueueSemaphoreTake(h, u32::MAX);
    }
    Ok(FOUND.with(Option::take))
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_ble_scan_connect() -> Handle {
    log!(3, c"PAD_SCAN: looking for ESP32 Gamepad");
    match scan() {
        Ok(Some(pad)) if !inkboy_ble_stopping() => {
            log!(3, c"PAD_CONNECT,rssi,%d", pad.rssi);
            let dev =
                unsafe { esp_hidh_dev_open(pad.address.as_ptr(), ESP_HID_TRANSPORT_BLE, pad.kind) };
            if dev.is_null() {
                log!(2, c"PAD_CONNECT_FAILED; retrying");
            }
            dev
        }
        Err(code) => {
            let name = unsafe { esp_err_to_name(code) };
            log!(2, c"PAD_SCAN_FAILED,%s", name);
            ptr::null_mut()
        }
        _ => ptr::null_mut(),
    }
}
