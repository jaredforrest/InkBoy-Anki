//! Dedicated USB boot. No game services or local file access during export.
use super::{
    CONFIG_FREERTOS_HZ, ESP_PM_CPU_FREQ_MAX, ESP_RST_SW, MSC_ALIGN, MSC_BASE, MSC_CARD,
    MSC_EVENT_id, MSC_EVENT_mount_point, MSC_PRESERVE, MSC_SIZE, MSC_mount_point, SD_CARD_ALIGN,
    SD_CARD_SIZE, TINYUSB_DEFAULT_TASK_AFFINITY, TINYUSB_DEFAULT_TASK_PRIO, TINYUSB_EVENT_ATTACHED,
    TINYUSB_EVENT_DETACHED, TINYUSB_MSC_EVENT_FORMAT_REQUIRED, TINYUSB_MSC_EVENT_MOUNT_COMPLETE,
    TINYUSB_MSC_STORAGE_MOUNT_USB, TINYUSB_PORT_FULL_SPEED_0, USB_ALIGN, USB_CORE, USB_EVENT_id,
    USB_PRIO, USB_SIZE, USB_STACK, USB_VBUS, USB_event_cb, USB_port, WS154_BATTERY_LATCH,
    WS154_BTN_BOOT, c_char, esp_err_to_name, esp_log_write, esp_reset_reason, gpio_get_level,
    prepare_board, vTaskDelay,
};
use core::{ffi::c_void, ptr};
type Handle = *mut c_void;
type Callback = extern "C" fn(*const u8, Handle);
unsafe extern "C" {
    fn gpio_hold_en(pin: i32) -> i32;
    fn esp_restart() -> !;
    fn esp_pm_lock_create(kind: usize, arg: i32, name: *const c_char, out: *mut Handle) -> i32;
    fn esp_pm_lock_acquire(lock: Handle) -> i32;
    fn inkboy_sd_init_raw(card: Handle) -> i32;
    fn inkboy_usb_sd_host_active(active: bool);
    fn tinyusb_msc_new_storage_sdmmc(config: *const u8, out: *mut Handle) -> i32;
    fn tinyusb_msc_set_storage_callback(
        callback: extern "C" fn(Handle, *const u8, Handle),
        arg: Handle,
    ) -> i32;
    fn tinyusb_driver_install(config: *const u8) -> i32;
}
const MAGIC: u32 = 0x53445553;
#[unsafe(link_section = ".rtc_noinit.usb_sd")]
static mut REQUEST: u32 = 0;
#[repr(C, align(4))]
struct Buffer<const N: usize>([u8; N]);
const _: () = assert!(USB_ALIGN == 4 && MSC_ALIGN == 4 && SD_CARD_ALIGN == 4);
static mut CARD: Buffer<SD_CARD_SIZE> = Buffer([0; SD_CARD_SIZE]);
#[unsafe(no_mangle)]
extern "C" fn usb_sd_take_boot_request() -> bool {
    // SAFETY: The boot task alone consumes and clears the retained request word before starting USB.
    unsafe {
        let requested =
            esp_reset_reason() == ESP_RST_SW && ptr::read_volatile(&raw const REQUEST) == MAGIC;
        ptr::write_volatile(&raw mut REQUEST, 0);
        requested
    }
}
fn restart(request: bool) -> ! {
    // SAFETY: Restart owns the retained request slot until the SDK resets the board.
    unsafe {
        gpio_hold_en(WS154_BATTERY_LATCH as i32);
        if request {
            ptr::write_volatile(&raw mut REQUEST, MAGIC);
        }
        esp_restart()
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_usb_sd_restart_for_mode() {
    restart(true)
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_usb_sd_restart_normal() {
    restart(false)
}
extern "C" fn attached(event: *const u8, _: Handle) {
    // SAFETY: TinyUSB supplies an event record whose ID offset is generated from the target SDK layout.
    unsafe {
        match event.add(USB_EVENT_id).cast::<usize>().read() {
            TINYUSB_EVENT_ATTACHED => inkboy_usb_sd_host_active(true),
            TINYUSB_EVENT_DETACHED => inkboy_usb_sd_host_active(false),
            _ => {}
        }
    }
}
extern "C" fn storage_event(_: Handle, event: *const u8, _: Handle) {
    // SAFETY: The SDK retains the event during this call. Only mount completion reads the mount point.
    unsafe {
        match event.add(MSC_EVENT_id).cast::<usize>().read() {
            TINYUSB_MSC_EVENT_FORMAT_REQUIRED => inkboy_usb_sd_host_active(false),
            TINYUSB_MSC_EVENT_MOUNT_COMPLETE => {
                let owner = event.add(MSC_EVENT_mount_point).cast::<usize>().read();
                inkboy_usb_sd_host_active(owner == TINYUSB_MSC_STORAGE_MOUNT_USB);
            }
            _ => {}
        }
    }
}
fn storage() -> i32 {
    let mut cfg = Buffer([0; MSC_SIZE]);
    let p = cfg.0.as_mut_ptr();
    let mut handle = ptr::null_mut();
    // SAFETY: The aligned storage descriptor uses SDK offsets and the static card outlives registration.
    unsafe {
        p.add(MSC_CARD)
            .cast::<Handle>()
            .write((&raw mut CARD).cast());
        p.add(MSC_mount_point)
            .cast::<usize>()
            .write(TINYUSB_MSC_STORAGE_MOUNT_USB);
        p.add(MSC_BASE)
            .cast::<*const c_char>()
            .write(c"/usb_sd".as_ptr());
        p.add(MSC_PRESERVE).write(1);
        let err = tinyusb_msc_new_storage_sdmmc(p, &mut handle);
        if err != 0 {
            return err;
        }
        tinyusb_msc_set_storage_callback(storage_event, ptr::null_mut())
    }
}
fn install() -> i32 {
    let mut cfg = Buffer([0; USB_SIZE]);
    let p = cfg.0.as_mut_ptr();
    // SAFETY: The USB config uses the target layout and its callbacks have static lifetime.
    unsafe {
        p.add(USB_port)
            .cast::<usize>()
            .write(TINYUSB_PORT_FULL_SPEED_0);
        p.add(USB_VBUS).cast::<i32>().write(-1);
        p.add(USB_STACK).cast::<usize>().write(8192);
        p.add(USB_PRIO).write(TINYUSB_DEFAULT_TASK_PRIO as u8);
        p.add(USB_CORE)
            .cast::<usize>()
            .write(TINYUSB_DEFAULT_TASK_AFFINITY);
        p.add(USB_event_cb).cast::<Callback>().write(attached);
        tinyusb_driver_install(p)
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_usb_sd_initialize() -> i32 {
    let mut err = prepare_board();
    // Hold the CPU frequency lock until reboot.
    let mut lock = ptr::null_mut();
    // SAFETY: USB startup owns the lock output slot and checks creation before using the handle.
    unsafe {
        if err == 0 {
            err = esp_pm_lock_create(ESP_PM_CPU_FREQ_MAX, 0, c"usb_sd".as_ptr(), &mut lock);
        }
        if err == 0 {
            err = esp_pm_lock_acquire(lock);
        }
        if err == 0 {
            err = inkboy_sd_init_raw((&raw mut CARD).cast());
        }
    }
    if err == 0 {
        err = storage();
    }
    if err == 0 {
        err = install();
    }
    err
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_usb_sd_log_error(error: i32) {
    // SAFETY: The static format takes one terminated SDK error name.
    unsafe {
        esp_log_write(
            1,
            c"usb_sd".as_ptr(),
            c"USB SD startup failed: %s".as_ptr(),
            esp_err_to_name(error),
        );
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_usb_sd_boot_down() -> bool {
    // SAFETY: The GPIO getter takes the board boot button pin by value.
    unsafe { gpio_get_level(WS154_BTN_BOOT as i32) == 0 }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_usb_sd_delay() {
    // SAFETY: The USB polling task can yield without holding a critical section.
    unsafe { vTaskDelay((CONFIG_FREERTOS_HZ / 50) as u32) }
}
