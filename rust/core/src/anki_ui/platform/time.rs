use crate::{
    clock::clock_set_utc,
    target_abi::sdk::{
        CONFIG_FREERTOS_HZ, CONFIG_LWIP_SNTP_MAX_SERVERS, IP_EVENT_STA_GOT_IP, LOCAL_TM_ALIGN,
        LOCAL_TM_SIZE, LOCAL_TM_tm_hour, LOCAL_TM_tm_min, LOCAL_TM_tm_yday, LOCAL_TM_tm_year,
        SNTP_CONFIG_ALIGN, SNTP_CONFIG_SIZE, SNTP_CONFIG_ip_event_to_renew, SNTP_CONFIG_servers,
    },
};
use core::{
    ffi::{c_char, c_void},
    ptr::null_mut,
};
#[repr(C)]
struct Sntp {
    smooth: bool,
    dhcp: bool,
    wait: bool,
    start: bool,
    callback: *const c_void,
    renew: bool,
    event: u32,
    index: usize,
    count: usize,
    servers: [*const c_char; CONFIG_LWIP_SNTP_MAX_SERVERS],
}
const _: () = {
    assert!(size_of::<Sntp>() == SNTP_CONFIG_SIZE);
    assert!(align_of::<Sntp>() == SNTP_CONFIG_ALIGN);
    assert!(core::mem::offset_of!(Sntp, servers) == SNTP_CONFIG_servers);
    assert!(core::mem::offset_of!(Sntp, event) == SNTP_CONFIG_ip_event_to_renew);
    assert!(LOCAL_TM_ALIGN == 4 && LOCAL_TM_SIZE % 4 == 0);
};
type Tm = [i32; LOCAL_TM_SIZE / 4];
unsafe extern "C" {
    fn localtime_r(t: *const i64, buf: *mut Tm) -> *mut Tm;
    fn gmtime_r(t: *const i64, buf: *mut Tm) -> *mut Tm;
    fn esp_netif_sntp_init(config: *const Sntp) -> i32;
    fn esp_netif_sntp_sync_wait(ticks: u32) -> i32;
    fn esp_netif_sntp_deinit();
    fn time(result: *mut i64) -> i64;
    fn gettimeofday(out: *mut Stamp, tz: *mut c_void) -> i32;
}
#[repr(C)]
struct Stamp {
    seconds: i64,
    micros: i32,
}
// Keep the Rust buffer in step with the target assertions in cmake/abi/checks.rs.
const _: () = {
    assert!(size_of::<Stamp>() == 16);
    assert!(core::mem::offset_of!(Stamp, micros) == 8);
};
#[unsafe(no_mangle)]
extern "C" fn inkboy_anki_current_millis() -> i64 {
    let mut now = Stamp {
        seconds: 0,
        micros: 0,
    };
    // SAFETY: the local Stamp provides the checked timeval layout. The unused timezone output is null.
    unsafe {
        gettimeofday(&mut now, null_mut());
    }
    now.seconds * 1000 + i64::from(now.micros) / 1000
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_anki_minutes_west(seconds: i64) -> i32 {
    let mut local = [0; LOCAL_TM_SIZE / 4];
    let mut utc = local;
    // SAFETY: the target time_t is 64 bits. Each reentrant conversion receives
    // a separate aligned SDK-sized tm buffer and the same immutable timestamp.
    unsafe {
        if localtime_r(&seconds, &mut local).is_null() || gmtime_r(&seconds, &mut utc).is_null() {
            return 0;
        }
    }
    let diff = |offset: usize| local[offset / 4] - utc[offset / 4];
    let years = diff(LOCAL_TM_tm_year);
    let days = if years == 0 {
        diff(LOCAL_TM_tm_yday)
    } else {
        years.signum()
    };
    -(days * 1440 + diff(LOCAL_TM_tm_hour) * 60 + diff(LOCAL_TM_tm_min))
}
#[unsafe(no_mangle)]
extern "C" fn inkboy_anki_sync_clock() -> bool {
    sync(true)
}
pub(crate) fn sync(update_rtc: bool) -> bool {
    let mut cfg = Sntp {
        smooth: false,
        dhcp: false,
        wait: true,
        start: true,
        callback: core::ptr::null(),
        renew: false,
        event: IP_EVENT_STA_GOT_IP as u32,
        index: 0,
        count: 1,
        servers: [core::ptr::null(); CONFIG_LWIP_SNTP_MAX_SERVERS],
    };
    cfg.servers[0] = c"pool.ntp.org".as_ptr();
    // SAFETY: the checked SDK configuration names one static server. The Wi-Fi owner
    // waits and deinitializes this instance before returning. time accepts a null output.
    unsafe {
        if esp_netif_sntp_init(&cfg) != 0 {
            return false;
        }
        let ok = esp_netif_sntp_sync_wait((CONFIG_FREERTOS_HZ * 12) as u32) == 0;
        esp_netif_sntp_deinit();
        if ok && update_rtc {
            clock_set_utc(time(null_mut()));
        }
        ok
    }
}
