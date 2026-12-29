//! ESP-IDF Bluedroid adapter. HID and GAP own all callback and scan buffers.
use super::*;
use crate::target_abi::sdk::*;
use core::ffi::{CStr, c_char};
type Handle = *mut c_void;
type Event = extern "C" fn(Handle, *const c_char, usize, *const u8);
type Gatt = unsafe extern "C" fn(u32, u8, Handle);
#[repr(C)]
struct Config {
    callback: Event,
    stack: u16,
    arg: Handle,
}
crate::target_abi::layout!(Config,HID_CONFIG_SIZE,HID_CONFIG_ALIGN,callback=>HID_CONFIG_callback,stack=>HID_CONFIG_event_stack_size,arg=>HID_CONFIG_callback_arg,);
unsafe extern "C" {
    static stdout: Handle;
    fn esp_hidh_dev_name_get(dev: Handle) -> *const c_char;
    fn esp_hidh_dev_dump(dev: Handle, out: Handle);
    fn esp_hidh_dev_open(addr: *const u8, transport: usize, kind: u8) -> Handle;
    fn esp_hidh_dev_close(dev: Handle) -> i32;
    fn esp_hid_scan(seconds: u32, count: *mut usize, result: *mut *const u8) -> i32;
    fn esp_hid_scan_results_free(result: *const u8);
    fn esp_hid_gap_init(mode: u8) -> i32;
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
    let status = unsafe { data.add(HID_STATUS).cast::<i32>().read() };
    inkboy_ble_open(status);
    let dev = unsafe { data.add(HID_DEVICE).cast::<Handle>().read() };
    let name = if status == 0 {
        unsafe { esp_hidh_dev_name_get(dev) }
    } else {
        c"failed".as_ptr()
    };
    log!(3, c"PAD_OPEN,status,%d,name,%s", status, name);
    if status == 0 {
        unsafe {
            esp_hidh_dev_dump(dev, stdout);
        }
    }
}
extern "C" fn event(_: Handle, _: *const c_char, id: usize, data: *const u8) {
    match id {
        ESP_HIDH_OPEN_EVENT => opened(data),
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
fn connect(mut item: *const u8) -> Handle {
    while !item.is_null() && !inkboy_ble_stopping() {
        let name = unsafe { item.add(HID_SCAN_name).cast::<*const c_char>().read() };
        let transport = unsafe { item.add(HID_SCAN_transport).cast::<usize>().read() };
        if transport == ESP_HID_TRANSPORT_BLE
            && !name.is_null()
            && unsafe { CStr::from_ptr(name) } == c"ESP32 Gamepad"
        {
            let rssi = unsafe { item.add(HID_SCAN_rssi).cast::<i8>().read() };
            log!(3, c"PAD_CONNECT,rssi,%d", rssi as i32);
            let opened = unsafe {
                esp_hidh_dev_open(
                    item.add(HID_SCAN_bda),
                    transport,
                    item.add(HID_ADDRESS_TYPE).cast::<u32>().read() as u8,
                )
            };
            if opened.is_null() {
                log!(2, c"PAD_CONNECT_FAILED; retrying");
            }
            return opened;
        }
        item = unsafe { item.add(HID_SCAN_next).cast::<*const u8>().read() };
    }
    ptr::null_mut()
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_ble_scan_connect() -> Handle {
    let mut count = 0;
    let mut results = ptr::null();
    log!(3, c"PAD_SCAN: looking for ESP32 Gamepad");
    let err = unsafe { esp_hid_scan(3, &mut count, &mut results) };
    let dev = if err == 0 {
        connect(results)
    } else {
        let name = unsafe { esp_err_to_name(err) };
        log!(2, c"PAD_SCAN_FAILED,%s", name);
        ptr::null_mut()
    };
    unsafe { esp_hid_scan_results_free(results) }
    dev
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_ble_init_stack() -> i32 {
    unsafe {
        let mut err = esp_hid_gap_init(HIDH_BLE_MODE as u8);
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
    unsafe {
        vTaskDelete(ptr::null_mut());
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_ble_spawn() -> bool {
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
    unsafe { esp_hidh_dev_close(device) }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_ble_delay(ms: u32) {
    unsafe { vTaskDelay((ms as u64 * CONFIG_FREERTOS_HZ as u64 / 1000) as u32) }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_ble_log_buttons(buttons: u8) {
    log!(3, c"PAD_BUTTONS,%02x", buttons as u32);
}
