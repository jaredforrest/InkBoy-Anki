#[path = "support/panel.rs"]
mod panel;
use inkboy_core::display_config::{DisplayConfig, display_config_set};
use panel::{host_panel, host_panel_reset};

unsafe extern "C" {
    fn host_fakes_reset();
    static mut host_clock_us: i64;
    fn screen_panel() -> *mut u8;
    fn screen_present(changed: bool) -> bool;
    fn screen_pending() -> u32;
    fn screen_partial_activations() -> u32;
    fn screen_service() -> i32;
    fn screen_card_buffer() -> *mut u8;
    fn screen_use_card_shades(enabled: bool, rotated: bool);
    fn screen_failed() -> bool;
}
fn standard_refreshes(p: *mut u8) {
    // SAFETY: The caller passes the active full panel buffer and only the host thread drives it.
    unsafe {
        assert!(screen_present(true));
        assert!(host_panel.fulls == 1 && !host_panel.explicit_masks && !host_panel.fast_transport);
        assert_eq!(screen_pending(), 0);
        assert!(
            screen_present(false)
                && screen_partial_activations() == 0
                && host_panel.stock_partials == 0
        );
        for i in 0..30 {
            *p.add(i) ^= 255;
            assert!(screen_present(true));
            assert!(host_panel.stock_partials == i as u32 + 1 && host_panel.fulls == 1);
            assert!(
                screen_partial_activations() == 1 && screen_pending() == 0 && !host_panel.analog
            );
        }
        assert!(screen_present(false) && host_panel.fulls == 1);
        *p.add(30) ^= 255;
        assert!(screen_present(true));
        assert!(host_panel.fulls == 2 && host_panel.stock_partials == 30);
        let physical = host_panel.physical;
        assert_eq!(std::slice::from_raw_parts(p, 5000), physical);
        host_clock_us += 1_000_000;
        assert!(screen_service() == 0 && host_panel.analog_offs == 0);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    // SAFETY: This process owns the panel and resets it before opening the standard display.
    unsafe {
        host_fakes_reset();
        host_panel_reset();
        let mut config = DisplayConfig {
            mode: 2,
            ..std::mem::zeroed()
        };
        display_config_set(&config);
        assert!(screen_card_buffer().is_null());
        let p = screen_panel();
        assert!(!p.is_null());
        p.write_bytes(255, 5000);
        standard_refreshes(p);
        config.mode = 1;
        display_config_set(&config);
        let body = screen_card_buffer();
        assert!(!body.is_null());
        body.write_bytes(0, 8800);
        *body = 0xe4;
        screen_use_card_shades(true, false);
        assert!(screen_present(true) && host_panel.explicit_masks && host_panel.fast_transport);
        assert_ne!(screen_pending(), 0);
        for _ in 0..64 {
            if screen_pending() == 0 {
                break;
            }
            assert!(screen_service() >= 0);
        }
        assert_eq!(screen_pending(), 0);
        screen_use_card_shades(false, false);
        config.mode = 2;
        display_config_set(&config);
        assert!(screen_present(true) && !host_panel.explicit_masks && !host_panel.fast_transport);
        *p.add(40) ^= 255;
        host_panel.scan_fails = true;
        assert!(!screen_present(true) && screen_failed());
        assert!(host_panel.stock_partials == 30);
    }
    0
}
