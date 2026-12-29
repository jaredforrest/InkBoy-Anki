//! Single-threaded fake for one isolated host regression process.
use inkboy_core::gray_plan::{Adaptive, Config, DEFAULT_CONFIG, valid};

#[repr(C)]
pub struct Backend {
    pub(crate) config: Config,
    pub(crate) adaptive: Adaptive,
    pub(crate) strength: u32,
    pub(crate) holds: u32,
    pub(crate) applies: u32,
    pub(crate) immediate: bool,
    pub(crate) adaptive_alloc_error: bool,
    pub(crate) history_memory: bool,
    pub(crate) weak_memory: bool,
}
const EMPTY: Backend = unsafe { std::mem::zeroed() };
fn check(c: &Adaptive) {
    assert!(c.history_mode <= 3 && c.weak_wl <= 2);
    assert!(c.return_delta.iter().all(|v| (-3..=3).contains(v)));
    assert!(
        c.reverse_percent
            .iter()
            .all(|&v| v == 0 || ((50..=200).contains(&v) && v % 25 == 0))
    );
}

#[unsafe(no_mangle)]
pub static mut fake_gray: Backend = EMPTY;
#[unsafe(no_mangle)]
pub extern "C" fn fake_gray_reset() {
    unsafe {
        fake_gray = Backend {
            config: DEFAULT_CONFIG,
            adaptive: Adaptive {
                history_mode: 3,
                weak_wl: 0,
                return_delta: [-1, 0, 0, 0, 0, 0],
                reverse_percent: [150, 0, 0, 0, 0, 0],
            },
            holds: 0xffff,
            ..EMPTY
        };
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_set_gray_config(config: *const Config) -> i32 {
    unsafe {
        let c = config.as_ref().unwrap();
        assert!(valid(c));
        fake_gray.config = *c;
        fake_gray.applies += 1;
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_reserve_gray_adaptive(config: *const Adaptive) -> i32 {
    unsafe {
        let c = config.as_ref().unwrap();
        check(c);
        let history = c.history_mode != 0;
        let weak = c.weak_wl != 0;
        if fake_gray.adaptive_alloc_error
            && ((history && !fake_gray.history_memory) || (weak && !fake_gray.weak_memory))
        {
            return 0x101;
        }
        fake_gray.history_memory |= history;
        fake_gray.weak_memory |= weak;
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_set_gray_adaptive(config: *const Adaptive) -> i32 {
    unsafe {
        let error = fast_display_reserve_gray_adaptive(config);
        if error != 0 {
            return error;
        }
        fake_gray.adaptive = *config;
        fake_gray.history_memory = (*config).history_mode != 0;
        fake_gray.weak_memory = (*config).weak_wl != 0;
        fake_gray.applies += 1;
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_gray_strength(preset: u32) -> i32 {
    assert!(preset < 4);
    unsafe {
        fake_gray.strength = preset;
        fake_gray.applies += 1;
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_gray_immediate(enabled: u32) -> i32 {
    unsafe {
        fake_gray.immediate = enabled != 0;
        fake_gray.applies += 1;
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_gray_holds(mask: u32) -> i32 {
    assert!(mask <= 0xffff && mask & 0x8421 == 0x8421);
    unsafe {
        fake_gray.holds = mask;
        fake_gray.applies += 1;
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn fast_display_set_gray_game(_: *const u8) {}
