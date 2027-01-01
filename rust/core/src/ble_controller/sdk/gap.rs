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
    // SAFETY: The ready semaphore exists before callback registration and has zero-sized items.
    unsafe {
        xQueueGenericSend(READY.load(SeqCst), ptr::null(), 0, 0);
    }
}
fn result(p: *const u8) {
    // SAFETY: The scan result callback receives an SDK record with the generated search event offset.
    let search = unsafe { p.add(BLE_search_evt).cast::<u32>().read() };
    if search == 1 {
        return signal();
    }
    if search != 0 {
        return;
    }
    // SAFETY: Only inquiry results reach the two byte-sized advertising length fields.
    let len = unsafe { *p.add(BLE_adv_data_len) as usize + *p.add(BLE_scan_rsp_len) as usize };
    if len > 62 {
        return;
    }
    // SAFETY: The checked combined length fits the SDK advertising storage retained during this callback.
    let data = unsafe { core::slice::from_raw_parts(p.add(BLE_ble_adv), len) };
    if !crate::advert::gamepad(data) {
        return;
    }
    // SAFETY: The inquiry record contains the six-byte address and scalar fields at the generated offsets.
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
        // SAFETY: The numeric comparison event contains the peer address at BLE_CONFIRM for this reply.
        ESP_GAP_BLE_NC_REQ_EVT => unsafe {
            esp_ble_confirm_reply(p.add(BLE_CONFIRM), true);
        },
        // SAFETY: The security request variant retains its peer address for the synchronous response.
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
    // SAFETY: The SDK binary semaphore representation uses one zero-sized queue item.
    let h = unsafe { xQueueGenericCreate(1, 0, 3) };
    if h.is_null() {
        return ESP_ERR_NO_MEM as i32;
    }
    READY.store(h, SeqCst);
    let mut controller = Controller(BT_DEFAULTS);
    let mut cfg = [false, false];
    // SAFETY: The stack owner provides initialized target-layout descriptors and a static GAP callback.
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
    // SAFETY: The connector retains params through the setup signal and the ready semaphore through scanning.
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
                // SAFETY: The copied six-byte address remains live throughout the SDK open request.
                unsafe { esp_hidh_dev_open(pad.address.as_ptr(), ESP_HID_TRANSPORT_BLE, pad.kind) };
            if dev.is_null() {
                log!(2, c"PAD_CONNECT_FAILED; retrying");
            }
            dev
        }
        Err(code) => {
            // SAFETY: The SDK returns a static terminated name for the scalar scan error.
            let name = unsafe { esp_err_to_name(code) };
            log!(2, c"PAD_SCAN_FAILED,%s", name);
            ptr::null_mut()
        }
        _ => ptr::null_mut(),
    }
}
