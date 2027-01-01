//! ESP-IDF Bluedroid adapter. HID and GAP own all callback and scan buffers.
use super::{
    SeqCst, c_void, inkboy_ble_closed, inkboy_ble_connect_task, inkboy_ble_input, inkboy_ble_open,
    inkboy_ble_stopping, ptr,
};
use crate::target_abi::sdk::{
    BLE_CONFIRM, BLE_REQ, BLE_adv_data_len, BLE_bda, BLE_ble_addr_type, BLE_ble_adv, BLE_rssi,
    BLE_scan_rsp_len, BLE_search_evt, BT_ALIGN, BT_DEFAULTS, BT_SIZE, CONFIG_FREERTOS_HZ,
    ESP_BLE_SM_AUTHEN_REQ_MODE, ESP_BLE_SM_IOCAP_MODE, ESP_ERR_NO_MEM, ESP_GAP_BLE_NC_REQ_EVT,
    ESP_GAP_BLE_SCAN_PARAM_SET_COMPLETE_EVT, ESP_GAP_BLE_SCAN_RESULT_EVT, ESP_GAP_BLE_SEC_REQ_EVT,
    ESP_HID_TRANSPORT_BLE, ESP_HIDH_CLOSE_EVENT, ESP_HIDH_INPUT_EVENT, ESP_HIDH_OPEN_EVENT,
    ESP_IO_CAP_NONE, ESP_LE_AUTH_BOND, HID_BYTES, HID_DEVICE, HID_LENGTH, HID_REPORT, HID_STATUS,
};
use core::ffi::c_char;
type Handle = *mut c_void;
type Event = extern "C" fn(Handle, *const c_char, usize, *const u8);
type Gatt = unsafe extern "C" fn(u32, u8, Handle);
#[repr(C)]
struct Config {
    callback: Event,
    stack: u16,
    arg: Handle,
}
crate::target_abi::layout!(Config, HID_CONFIG_SIZE, HID_CONFIG_ALIGN, callback => HID_CONFIG_callback,
    stack => HID_CONFIG_event_stack_size, arg => HID_CONFIG_callback_arg,);
unsafe extern "C" {
    static stdout: Handle;
    fn esp_hidh_dev_name_get(dev: Handle) -> *const c_char;
    fn esp_hidh_dev_dump(dev: Handle, out: Handle);
    fn esp_hidh_dev_open(addr: *const u8, transport: usize, kind: u8) -> Handle;
    fn esp_hidh_dev_close(dev: Handle) -> i32;
    fn esp_ble_gattc_register_callback(callback: Gatt) -> i32;
    fn esp_hidh_gattc_event_handler(event: u32, interface: u8, data: Handle);
    fn esp_ble_gap_set_security_param(kind: usize, data: *mut u8, size: u8) -> i32;
    fn esp_hidh_init(config: *const Config) -> i32;
    fn esp_err_to_name(code: i32) -> *const c_char;
    fn esp_log_write(level: i32, tag: *const c_char, fmt: *const c_char, ...);
    fn vTaskDelay(ticks: u32);
    fn vTaskDelete(h: Handle);
    fn xTaskCreatePinnedToCore(
        entry: unsafe extern "C" fn(Handle),
        name: *const c_char,
        stack: u32,
        arg: Handle,
        priority: u32,
        out: *mut Handle,
        core: i32,
    ) -> i32;
}
macro_rules! log{($level:expr,$fmt:expr $(,$arg:expr)*)=>{{
 unsafe{esp_log_write($level,c"gamepad".as_ptr(),$fmt.as_ptr() $(,$arg)*);}
}}}
fn opened(data: *const u8) {
    // SAFETY: Only an SDK open event reaches this function. Its status offset comes from the target layout.
    let status = unsafe { data.add(HID_STATUS).cast::<i32>().read() };
    if status != 0 {
        inkboy_ble_open(status);
        log!(3, c"PAD_OPEN,status,%d,name,failed", status);
        return;
    }
    // SAFETY: The SDK supplies the device field in the successful open variant.
    let dev = unsafe { data.add(HID_DEVICE).cast::<Handle>().read() };
    if dev.is_null() {
        inkboy_ble_closed();
        return;
    }
    inkboy_ble_open(status);
    // SAFETY: The successful open callback retains this non-null device.
    let name = unsafe { esp_hidh_dev_name_get(dev) };
    let name = if name.is_null() { c"unnamed".as_ptr() } else { name };
    log!(3, c"PAD_OPEN,status,%d,name,%s", status, name);
    // SAFETY: The callback still holds the device. Only pass a live console stream to the SDK.
    unsafe {
        if !stdout.is_null() {
            esp_hidh_dev_dump(dev, stdout);
        }
    }
}
extern "C" fn event(_: Handle, _: *const c_char, id: usize, data: *const u8) {
    match id {
        ESP_HIDH_OPEN_EVENT => opened(data),
        // SAFETY: SDK input offsets select the report ID, buffer and size. The callback copies before returning.
        ESP_HIDH_INPUT_EVENT => unsafe {
            inkboy_ble_input(
                data.add(HID_REPORT).cast::<u16>().read().into(),
                data.add(HID_BYTES).cast::<*const u8>().read(),
                data.add(HID_LENGTH).cast::<u16>().read().into(),
            );
        },
        ESP_HIDH_CLOSE_EVENT => {
            inkboy_ble_closed();
            log!(3, c"PAD_DISCONNECTED: released all buttons; rescanning");
        }
        _ => {}
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_ble_init_stack() -> i32 {
    // SAFETY: The owner registers static callbacks and keeps each parameter byte live during the SDK copy.
    unsafe {
        let mut err = gap::init();
        if err != 0 {
            return err;
        }
        err = esp_ble_gattc_register_callback(esp_hidh_gattc_event_handler);
        if err != 0 {
            return err;
        }
        for (kind, value) in [
            (ESP_BLE_SM_AUTHEN_REQ_MODE, ESP_LE_AUTH_BOND),
            (ESP_BLE_SM_IOCAP_MODE, ESP_IO_CAP_NONE),
        ] {
            let mut byte = value as u8;
            err = esp_ble_gap_set_security_param(kind, &mut byte, 1);
            if err != 0 {
                return err;
            }
        }
        esp_hidh_init(&Config {
            callback: event,
            stack: 4096,
            arg: ptr::null_mut(),
        })
    }
}
extern "C" fn task(_: Handle) {
    inkboy_ble_connect_task();
    // SAFETY: The task entry deletes only itself after the connector loop returns.
    unsafe {
        vTaskDelete(ptr::null_mut());
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_ble_spawn() -> bool {
    // SAFETY: The static task entry takes an unused null context and the task output is optional.
    unsafe {
        xTaskCreatePinnedToCore(
            task,
            c"pad_connect".as_ptr(),
            6144,
            ptr::null_mut(),
            2,
            ptr::null_mut(),
            0,
        ) == 1
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_ble_close(device: Handle) -> i32 {
    // SAFETY: The controller passes the SDK device obtained from its completed connection attempt.
    unsafe { esp_hidh_dev_close(device) }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_ble_delay(ms: u32) {
    // SAFETY: The connector and controller wait loops run in task context.
    unsafe { vTaskDelay((ms as u64 * CONFIG_FREERTOS_HZ as u64 / 1000) as u32) }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_ble_log_buttons(buttons: u8) {
    log!(3, c"PAD_BUTTONS,%02x", buttons as u32);
}
mod gap;
