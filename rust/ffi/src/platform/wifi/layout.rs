//! SDK buffer layout and bounds used by the Wi-Fi station lifecycle.
use super::super::sdk::{
    WIFI_HOOKS_SIZE, WIFI_INIT_ALIGN, WIFI_INIT_SIZE, WIFI_INIT_osi_funcs,
    WIFI_INIT_wpa_crypto_funcs, WIFI_PASSWORD, WIFI_SSID, WIFI_STATION_ALIGN, WIFI_STATION_SIZE,
};

#[repr(C, align(8))]
pub(super) struct Init(pub(super) [u8; WIFI_INIT_SIZE]);
#[repr(C, align(4))]
pub(super) struct Station(pub(super) [u8; WIFI_STATION_SIZE]);
const _: () = {
    assert!(WIFI_INIT_ALIGN == 8 && WIFI_INIT_osi_funcs == 0);
    assert!(
        WIFI_STATION_ALIGN == 4
            && WIFI_SSID + 32 <= WIFI_PASSWORD
            && WIFI_PASSWORD + 64 <= WIFI_STATION_SIZE
    );
    assert!(WIFI_INIT_wpa_crypto_funcs + WIFI_HOOKS_SIZE <= WIFI_INIT_SIZE);
};
