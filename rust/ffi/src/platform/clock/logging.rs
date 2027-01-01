use super::{esp_err_to_name, esp_log_write};
#[unsafe(no_mangle)]
extern "C" fn inkboy_clock_log_absent(err: i32, valid: bool) {
    // SAFETY: The SDK returns a static error name for %s and the validity flag is widened to unsigned.
    unsafe {
        esp_log_write(
            2,
            c"clock".as_ptr(),
            c"CLOCK_RTC_ABSENT,error,%s,system_time_kept,%u\n".as_ptr(),
            esp_err_to_name(err),
            u32::from(valid),
        )
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_clock_log_read(when: i64, rail: bool) {
    // SAFETY: The timestamp and widened rail flag match the signed long long and unsigned conversions.
    unsafe {
        esp_log_write(
            3,
            c"clock".as_ptr(),
            c"CLOCK_RTC,unix,%lld,rail,%u\n".as_ptr(),
            when,
            u32::from(rail),
        )
    }
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_clock_log_reset(control: u8, seconds: u8, when: i64, err: i32) {
    // SAFETY: The hexadecimal bytes are widened and the SDK supplies the final terminated error string.
    unsafe {
        esp_log_write(
            2,
            c"clock".as_ptr(),
            c"CLOCK_RTC_RESET,control,0x%02x,seconds,0x%02x,unix,%lld,write,%s\n".as_ptr(),
            control as u32,
            seconds as u32,
            when,
            esp_err_to_name(err),
        )
    }
}
