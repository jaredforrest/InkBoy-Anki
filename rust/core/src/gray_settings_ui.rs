//! Grayscale tuning menus and transactional backend/profile updates.
use crate::{
    display_preset::{Preset, active_preset, display_preset_set_active},
    exclusive::Critical,
    gray_profile::valid as profile_valid,
};
use core::{
    ffi::{CStr, c_char, c_int},
    fmt::{self, Write},
    ptr,
};
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GrayConfig {
    version: u8,
    dose: [[u8; 4]; 4],
    retarget_gain: u8,
    scan_policy: u8,
}
crate::target_abi::layout!(GrayConfig, GRAY_CONFIG_T_SIZE, GRAY_CONFIG_T_ALIGN,
    version => GRAY_CONFIG_T_version,
    dose => GRAY_CONFIG_T_dose,
    retarget_gain => GRAY_CONFIG_T_retarget_gain,
    scan_policy => GRAY_CONFIG_T_scan_policy,
);
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Adaptive {
    history_mode: u8,
    weak_wl: u8,
    return_delta: [i8; 6],
    reverse_percent: [u8; 6],
}
crate::target_abi::layout!(Adaptive, GRAY_ADAPTIVE_T_SIZE, GRAY_ADAPTIVE_T_ALIGN,
    history_mode => GRAY_ADAPTIVE_T_history_mode,
    weak_wl => GRAY_ADAPTIVE_T_weak_wl,
    return_delta => GRAY_ADAPTIVE_T_return_delta,
    reverse_percent => GRAY_ADAPTIVE_T_reverse_percent,
);
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Profile {
    version: u8,
    tuning: GrayConfig,
    strength: u8,
    immediate: u8,
    holds_lo: u8,
    holds_hi: u8,
    adaptive: Adaptive,
}
crate::target_abi::layout!(Profile, GRAY_PROFILE_T_SIZE, GRAY_PROFILE_T_ALIGN,
    version => GRAY_PROFILE_T_version,
    tuning => GRAY_PROFILE_T_tuning,
    strength => GRAY_PROFILE_T_strength,
    immediate => GRAY_PROFILE_T_immediate,
    holds_lo => GRAY_PROFILE_T_holds_lo,
    holds_hi => GRAY_PROFILE_T_holds_hi,
    adaptive => GRAY_PROFILE_T_adaptive,
);
const DEFAULT_CONFIG: GrayConfig = GrayConfig {
    version: 1,
    dose: if cfg!(feature = "gdem") {
        [[0, 3, 4, 10], [5, 0, 3, 6], [6, 3, 0, 5], [9, 4, 2, 0]]
    } else {
        [[0, 2, 4, 7], [4, 0, 2, 6], [4, 3, 0, 5], [7, 6, 3, 0]]
    },
    retarget_gain: 2,
    scan_policy: 0,
};
const DEFAULT_ADAPTIVE: Adaptive = if cfg!(feature = "gdem") {
    Adaptive {
        history_mode: 3,
        weak_wl: 0,
        return_delta: [-2, -1, 0, 0, 0, -1],
        reverse_percent: [150, 0, 150, 200, 0, 0],
    }
} else {
    Adaptive {
        history_mode: 3,
        weak_wl: 0,
        return_delta: [-1, 0, 0, 0, 0, 0],
        reverse_percent: [150, 0, 0, 0, 0, 0],
    }
};
const DEFAULT_HOLDS: u16 = if cfg!(feature = "gdem") {
    0x8463
} else {
    0xe667
};
static PROFILE: Critical<Profile> = Critical::new(Profile {
    version: 3,
    tuning: DEFAULT_CONFIG,
    strength: 0,
    immediate: 1,
    holds_lo: DEFAULT_HOLDS as u8,
    holds_hi: (DEFAULT_HOLDS >> 8) as u8,
    adaptive: DEFAULT_ADAPTIVE,
});

unsafe extern "C" {
    fn fast_display_set_gray_config(config: *const GrayConfig) -> c_int;
    fn fast_display_set_gray_strength(value: u32) -> c_int;
    fn fast_display_set_gray_immediate(value: u32) -> c_int;
    fn fast_display_set_gray_holds(value: u32) -> c_int;
    fn fast_display_reserve_gray_adaptive(config: *const Adaptive) -> c_int;
    fn fast_display_set_gray_adaptive(config: *const Adaptive) -> c_int;
    fn screen_failed() -> bool;
    fn menu_choose(
        title: *const c_char,
        subtitle: *const c_char,
        items: *const *const c_char,
        count: u32,
        selected: *mut u32,
        direction: *mut c_int,
    ) -> c_int;
    fn menu_notice(title: *const c_char, line1: *const c_char, line2: *const c_char);
    fn gray_settings_ui_transition_test();
    #[cfg(target_arch = "xtensa")]
    fn esp_log_write(level: c_int, tag: *const c_char, format: *const c_char, ...);
    #[cfg(not(target_arch = "xtensa"))]
    fn host_log(level: c_char, tag: *const c_char, format: *const c_char, ...);
}
macro_rules! log {
    ($format:expr $(,$value:expr)*) => {{
        #[cfg(target_arch="xtensa")]
        unsafe{esp_log_write(3,c"player".as_ptr(),$format.as_ptr() $(,$value)*);}
        #[cfg(not(target_arch="xtensa"))]
        unsafe{host_log(b'I' as c_char,c"player".as_ptr(),$format.as_ptr() $(,$value)*);}
    }}
}
#[unsafe(no_mangle)]
pub extern "C" fn gray_profile_current() -> Profile {
    PROFILE.with(|profile| *profile)
}

#[cfg(not(target_arch = "xtensa"))]
#[unsafe(no_mangle)]
pub extern "C" fn inkboy_test_gray_profile_seed(profile: Profile) {
    PROFILE.with(|current| *current = profile);
}

impl Profile {
    fn holds(&self) -> u16 {
        u16::from_le_bytes([self.holds_lo, self.holds_hi])
    }
}

fn to_bytes(profile: Profile) -> [u8; 38] {
    let mut bytes = [0; 38];
    bytes[0] = profile.version;
    bytes[1] = profile.tuning.version;
    for (i, row) in profile.tuning.dose.iter().enumerate() {
        bytes[2 + i * 4..6 + i * 4].copy_from_slice(row);
    }
    bytes[18] = profile.tuning.retarget_gain;
    bytes[19] = profile.tuning.scan_policy;
    bytes[20] = profile.strength;
    bytes[21] = profile.immediate;
    bytes[22] = profile.holds_lo;
    bytes[23] = profile.holds_hi;
    bytes[24] = profile.adaptive.history_mode;
    bytes[25] = profile.adaptive.weak_wl;
    for (i, &delta) in profile.adaptive.return_delta.iter().enumerate() {
        bytes[26 + i] = delta as u8;
    }
    bytes[32..38].copy_from_slice(&profile.adaptive.reverse_percent);
    bytes
}

fn from_bytes(bytes: [u8; 38]) -> Profile {
    let mut dose = [[0; 4]; 4];
    for (i, row) in dose.iter_mut().enumerate() {
        row.copy_from_slice(&bytes[2 + i * 4..6 + i * 4]);
    }
    let mut return_delta = [0; 6];
    for (delta, &value) in return_delta.iter_mut().zip(&bytes[26..32]) {
        *delta = value as i8;
    }
    let mut reverse_percent = [0; 6];
    reverse_percent.copy_from_slice(&bytes[32..38]);
    Profile {
        version: bytes[0],
        tuning: GrayConfig {
            version: bytes[1],
            dose,
            retarget_gain: bytes[18],
            scan_policy: bytes[19],
        },
        strength: bytes[20],
        immediate: bytes[21],
        holds_lo: bytes[22],
        holds_hi: bytes[23],
        adaptive: Adaptive {
            history_mode: bytes[24],
            weak_wl: bytes[25],
            return_delta,
            reverse_percent,
        },
    }
}
fn voltage_locked() -> bool {
    if cfg!(feature = "gdem") {
        notice(
            c"FIXED SETTING",
            c"THIS PANEL KEEPS ITS",
            c"FACTORY VOLTAGES",
        );
        true
    } else {
        false
    }
}
fn notice(title: &CStr, line1: &CStr, line2: &CStr) {
    unsafe {
        menu_notice(title.as_ptr(), line1.as_ptr(), line2.as_ptr());
    }
}
fn error(first: &CStr, last: &CStr) {
    notice(c"SETTINGS ERROR", first, last);
}
fn retarget(c: GrayConfig) -> u32 {
    50 + 25 * u32::from(c.retarget_gain)
}
fn log_doses(config: GrayConfig) {
    for (from, values) in config.dose.into_iter().enumerate() {
        log!(
            c"PLAYER_GRAY_DOSES,from,%u,K,%u,D,%u,L,%u,W,%u",
            from as u32,
            u32::from(values[0]),
            u32::from(values[1]),
            u32::from(values[2]),
            u32::from(values[3])
        );
    }
}
fn apply(mut profile: Profile) -> bool {
    if cfg!(feature = "gdem") {
        profile.strength = 0;
        profile.adaptive.weak_wl = 0;
    }
    if unsafe { fast_display_set_gray_adaptive(&profile.adaptive) } != 0 {
        return false;
    }
    let holds = u16::from_le_bytes([profile.holds_lo, profile.holds_hi]);
    unsafe {
        fast_display_set_gray_config(&profile.tuning);
        fast_display_set_gray_strength(u32::from(profile.strength));
        fast_display_set_gray_immediate(u32::from(profile.immediate != 0));
        fast_display_set_gray_holds(u32::from(holds));
    }
    PROFILE.with(|current| *current = profile);
    let a = profile.adaptive;
    log!(c"PLAYER_GRAY_PROFILE,strength,%u,immediate,%u,holds,%u,retarget,%u,scans,%u,history,%u,weak_wl,%u,return_lkl,%d,return_dkd,%d,return_dwd,%d,return_lwl,%d,reverse_lkl,%u,reverse_dkd,%u,reverse_dwd,%u,reverse_lwl,%u,return_dld,%d,return_ldl,%d,reverse_dld,%u,reverse_ldl,%u",
        u32::from(profile.strength),u32::from(profile.immediate),u32::from(holds),retarget(profile.tuning),u32::from(profile.tuning.scan_policy),u32::from(a.history_mode),u32::from(a.weak_wl),
        i32::from(a.return_delta[0]),i32::from(a.return_delta[1]),i32::from(a.return_delta[2]),i32::from(a.return_delta[3]),u32::from(a.reverse_percent[0]),u32::from(a.reverse_percent[1]),u32::from(a.reverse_percent[2]),u32::from(a.reverse_percent[3]),i32::from(a.return_delta[4]),i32::from(a.return_delta[5]),u32::from(a.reverse_percent[4]),u32::from(a.reverse_percent[5]));
    log_doses(profile.tuning);
    true
}
/// # Safety
/// Preset must point to an initialized preset.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_settings_ui_activate(preset: *const Preset, modified: bool) -> c_int {
    let Some(preset) = (unsafe { preset.as_ref() }) else {
        return 0x102;
    };
    if preset.mode != 1 || !profile_valid(&preset.gray) {
        return 0x102;
    }
    let profile = from_bytes(preset.gray);
    let previous = gray_profile_current();
    let changed = profile.adaptive != previous.adaptive;
    let status = if changed {
        unsafe { fast_display_reserve_gray_adaptive(&profile.adaptive) }
    } else {
        0
    };
    if status != 0 {
        if changed {
            unsafe {
                fast_display_set_gray_adaptive(&previous.adaptive);
            }
        }
        return status;
    }
    let status = unsafe { display_preset_set_active(preset, modified) };
    if status != 0 {
        if changed {
            unsafe {
                fast_display_set_gray_adaptive(&previous.adaptive);
            }
        }
        return status;
    }
    if apply(profile) { 0 } else { 0x101 }
}
fn commit(profile: Profile) -> bool {
    let Some(mut next) = active_preset(1) else {
        return false;
    };
    next.gray = to_bytes(profile);
    (unsafe { display_preset_set_active(&next, true) }) == 0
}
fn strength_save(value: u32) -> bool {
    if value > 3 || voltage_locked() {
        return false;
    }
    let mut profile = gray_profile_current();
    profile.strength = value as u8;
    if !commit(profile) {
        error(c"COULD NOT SAVE STRENGTH", c"CURRENT VALUE STILL ACTIVE");
        return false;
    }
    unsafe {
        PROFILE.with(|current| *current = profile);
        fast_display_set_gray_strength(value);
    }
    log!(c"PLAYER_GRAY_STRENGTH_SAVED,preset,%u", value);
    true
}
fn immediate_save(enabled: bool) -> bool {
    let mut profile = gray_profile_current();
    profile.immediate = u8::from(enabled);
    if !commit(profile) {
        error(c"COULD NOT SAVE HOLD TIMING", c"CURRENT VALUE STILL ACTIVE");
        return false;
    }
    unsafe {
        PROFILE.with(|current| *current = profile);
        fast_display_set_gray_immediate(u32::from(enabled));
    }
    log!(c"PLAYER_GRAY_IMMEDIATE,enabled,%u", u32::from(enabled));
    true
}
fn holds_save(value: u16) -> bool {
    if value & 0x8421 != 0x8421 {
        return false;
    }
    let mut profile = gray_profile_current();
    [profile.holds_lo, profile.holds_hi] = value.to_le_bytes();
    if !commit(profile) {
        error(c"COULD NOT SAVE PAIR HOLDS", c"CURRENT VALUES STILL ACTIVE");
        return false;
    }
    unsafe {
        PROFILE.with(|current| *current = profile);
        fast_display_set_gray_holds(u32::from(value));
    }
    log!(c"PLAYER_GRAY_PAIR_HOLDS,mask,%u", u32::from(value));
    true
}
fn settings_save(next: GrayConfig) -> bool {
    let mut profile = gray_profile_current();
    profile.tuning = next;
    if !profile_valid(&to_bytes(profile)) {
        return false;
    }
    if !commit(profile) {
        error(c"COULD NOT SAVE SETTINGS", c"CURRENT SETTINGS KEPT");
        return false;
    }
    unsafe {
        PROFILE.with(|current| *current = profile);
        fast_display_set_gray_config(&next);
    }
    log!(
        c"PLAYER_GRAY_SETTINGS,retarget_percent,%u,scan_policy,%u",
        retarget(next),
        u32::from(next.scan_policy)
    );
    log_doses(next);
    true
}
struct Label {
    bytes: [u8; 40],
    used: usize,
}
impl Label {
    fn new() -> Self {
        Self {
            bytes: [0; 40],
            used: 0,
        }
    }
    fn ptr(&self) -> *const c_char {
        self.bytes.as_ptr().cast()
    }
}
impl Write for Label {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let len = text.len().min(39 - self.used);
        self.bytes[self.used..self.used + len].copy_from_slice(&text.as_bytes()[..len]);
        self.used += len;
        self.bytes[self.used] = 0;
        Ok(())
    }
}
fn choose(
    title: &CStr,
    subtitle: &CStr,
    items: &[*const c_char],
    selected: &mut u32,
    direction: &mut c_int,
) -> c_int {
    unsafe {
        menu_choose(
            title.as_ptr(),
            subtitle.as_ptr(),
            items.as_ptr(),
            items.len() as u32,
            selected,
            direction,
        )
    }
}
fn dose_settings(lighten: bool) {
    let pairs = if lighten {
        [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]]
    } else {
        [[3, 2], [3, 1], [3, 0], [2, 1], [2, 0], [1, 0]]
    };
    let names = ["BLACK", "DARK", "LIGHT", "WHITE"];
    let mut selected = 0;
    while !unsafe { screen_failed() } {
        let mut labels: [Label; 12] = core::array::from_fn(|_| Label::new());
        let mut items = [ptr::null(); 13];
        let config = gray_profile_current().tuning;
        let holds = gray_profile_current().holds();
        for (i, [from, to]) in pairs.into_iter().enumerate() {
            let _ = write!(
                labels[2 * i],
                "{} > {}: {}",
                names[from],
                names[to],
                config.dose[from][to]
            );
            let _ = write!(
                labels[2 * i + 1],
                "{} > {} HOLD: {}",
                names[from],
                names[to],
                if holds & (1 << (from * 4 + to)) != 0 {
                    "ON"
                } else {
                    "OFF"
                }
            );
            items[2 * i] = labels[2 * i].ptr();
            items[2 * i + 1] = labels[2 * i + 1].ptr();
        }
        items[12] = c"\x1bBACK".as_ptr();
        let mut direction = 1;
        let choice = choose(
            if lighten {
                c"LIGHTEN DOSES"
            } else {
                c"DARKEN DOSES"
            },
            if gray_profile_current().immediate != 0 {
                c"LEFT/RIGHT: DOSE OR HOLD"
            } else {
                c"PAIR MODE OFF - HOLDS INACTIVE"
            },
            &items,
            &mut selected,
            &mut direction,
        );
        if choice < 0 || choice == 12 {
            return;
        }
        let [from, to] = pairs[choice as usize / 2];
        if choice & 1 != 0 {
            holds_save(holds ^ (1 << (from * 4 + to)));
            continue;
        }
        let mut next = config;
        let dose = &mut next.dose[from][to];
        if direction > 0 && *dose < 12 {
            *dose += 1;
        }
        if direction < 0 && *dose > 1 {
            *dose -= 1;
        }
        if next != config {
            settings_save(next);
        }
    }
}
fn adaptive_save(next: Adaptive) -> bool {
    let mut profile = gray_profile_current();
    profile.adaptive = next;
    if !profile_valid(&to_bytes(profile)) {
        return false;
    }
    let Some(mut preset) = active_preset(1) else {
        return false;
    };
    preset.gray = to_bytes(profile);
    let status = unsafe { gray_settings_ui_activate(&preset, true) };
    if status != 0 {
        error(c"COULD NOT APPLY HISTORY", c"CURRENT SETTINGS KEPT");
    }
    status == 0
}
#[unsafe(no_mangle)]
pub extern "C" fn gray_adaptive_route_settings(route: u32) {
    let route = route as usize;
    let names = [
        c"LIGHT > BLACK > LIGHT",
        c"DARK > BLACK > DARK",
        c"DARK > WHITE > DARK",
        c"LIGHT > WHITE > LIGHT",
        c"DARK > LIGHT > DARK",
        c"LIGHT > DARK > LIGHT",
    ];
    let mut selected = 0;
    while !unsafe { screen_failed() } {
        let adaptive = gray_profile_current().adaptive;
        let mut done = Label::new();
        let mut reverse = Label::new();
        let _ = write!(done, "COMPLETED DOSE: {:+}", adaptive.return_delta[route]);
        let gain = adaptive.reverse_percent[route];
        if gain != 0 {
            let _ = write!(reverse, "REVERSE DOSE: {gain}%");
        } else {
            let _ = write!(reverse, "REVERSE DOSE: BASE");
        }
        let items = [
            done.ptr(),
            reverse.ptr(),
            c"RUN TRANSITION TEST".as_ptr(),
            c"\x1bBACK".as_ptr(),
        ];
        let mut direction = 1;
        let choice = choose(
            names[route],
            c"REQUIRES HISTORY MODE",
            &items,
            &mut selected,
            &mut direction,
        );
        if choice < 0 || choice == 3 {
            return;
        }
        if choice == 2 {
            unsafe {
                gray_settings_ui_transition_test();
            }
            continue;
        }
        let mut next = adaptive;
        let increment = if direction > 0 { 1 } else { -1 };
        if choice == 0 {
            let value = i32::from(next.return_delta[route]) + increment;
            if (-3..=3).contains(&value) {
                next.return_delta[route] = value as i8;
            }
        } else {
            let index = if gain != 0 {
                i32::from(gain) / 25 - 1
            } else {
                0
            };
            let index = index + increment;
            if (0..=7).contains(&index) {
                next.reverse_percent[route] = if index == 0 {
                    0
                } else {
                    ((index + 1) * 25) as u8
                };
            }
        }
        if next != adaptive {
            adaptive_save(next);
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn gray_adaptive_settings() {
    let modes = ["OFF", "RETURNS", "REVERSALS", "BOTH"];
    let strengths = ["NORMAL", "11V", "8.8V"];
    let mut selected = 0;
    while !unsafe { screen_failed() } {
        let adaptive = gray_profile_current().adaptive;
        let mut history = Label::new();
        let mut weak = Label::new();
        let _ = write!(
            history,
            "HISTORY: {}",
            modes[adaptive.history_mode as usize]
        );
        let _ = write!(
            weak,
            "SETTLED W>L: {}",
            strengths[adaptive.weak_wl as usize]
        );
        let items = [
            history.ptr(),
            weak.ptr(),
            c"L > K > L CONTROLS".as_ptr(),
            c"D > K > D CONTROLS".as_ptr(),
            c"D > W > D CONTROLS".as_ptr(),
            c"L > W > L CONTROLS".as_ptr(),
            c"D > L > D CONTROLS".as_ptr(),
            c"L > D > L CONTROLS".as_ptr(),
            c"RUN TRANSITION TEST".as_ptr(),
            c"RESET THESE OPTIONS".as_ptr(),
            c"\x1bBACK".as_ptr(),
        ];
        let mut direction = 1;
        let choice = choose(
            c"GRAYSCALE HISTORY / DRIVE",
            c"LIVE / SAVED / NO CLEAN",
            &items,
            &mut selected,
            &mut direction,
        );
        if choice < 0 || choice == 10 {
            return;
        }
        if (2..=7).contains(&choice) {
            gray_adaptive_route_settings(choice as u32 - 2);
            continue;
        }
        if choice == 8 {
            unsafe {
                gray_settings_ui_transition_test();
            }
            continue;
        }
        let mut next = adaptive;
        if choice == 0 {
            next.history_mode = (next.history_mode + if direction > 0 { 1 } else { 3 }) % 4;
        } else if choice == 1 {
            if voltage_locked() {
                continue;
            }
            next.weak_wl = (next.weak_wl + if direction > 0 { 1 } else { 2 }) % 3;
        } else {
            next = DEFAULT_ADAPTIVE;
        }
        if next != adaptive {
            adaptive_save(next);
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn gray_settings_ui_open() {
    let strengths = ["STOCK -15V", "WEAKER -13V", "WEAKER -11V", "WEAKER -9V"];
    let mut selected = 0;
    while !unsafe { screen_failed() } {
        let config = gray_profile_current().tuning;
        let strength_value = gray_profile_current().strength;
        let immediate = gray_profile_current().immediate != 0;
        let mut gain = Label::new();
        let mut scans = Label::new();
        let mut strength = Label::new();
        let mut pair = Label::new();
        let _ = write!(gain, "RETARGET DOSE: {}%", retarget(config));
        let _ = write!(
            scans,
            "SCANS/FRAME: {}",
            if immediate {
                "PAIR"
            } else if config.scan_policy != 0 {
                "1"
            } else {
                "AUTO 1-2"
            }
        );
        let _ = write!(strength, "LIGHTEN: {}", strengths[strength_value as usize]);
        let _ = write!(
            pair,
            "PAIR HOLD MODE: {}",
            if immediate { "ON" } else { "OFF" }
        );
        let items = [
            c"LIGHTEN DOSES".as_ptr(),
            c"DARKEN DOSES".as_ptr(),
            gain.ptr(),
            scans.ptr(),
            c"RUN TRANSITION TEST".as_ptr(),
            strength.ptr(),
            pair.ptr(),
            c"HISTORY / SELECTIVE".as_ptr(),
            c"\x1bBACK".as_ptr(),
        ];
        let mut direction = 1;
        let choice = choose(
            c"GRAYSCALE TUNING",
            c"LIVE / SAVED / NO CLEAN",
            &items,
            &mut selected,
            &mut direction,
        );
        match choice {
            c if c < 0 || c == 8 => return,
            7 => gray_adaptive_settings(),
            6 => {
                immediate_save(!immediate);
            }
            5 => {
                let value = if direction > 0 {
                    strength_value.saturating_add(1).min(3)
                } else {
                    strength_value.saturating_sub(1)
                };
                if value != strength_value {
                    strength_save(u32::from(value));
                }
            }
            4 => unsafe { gray_settings_ui_transition_test() },
            0 | 1 => dose_settings(choice == 0),
            _ => {
                let mut next = config;
                if choice == 2 {
                    if direction > 0 && next.retarget_gain < 4 {
                        next.retarget_gain += 1;
                    }
                    if direction < 0 && next.retarget_gain > 0 {
                        next.retarget_gain -= 1;
                    }
                } else {
                    if immediate {
                        continue;
                    }
                    next.scan_policy ^= 1;
                }
                if next != config {
                    settings_save(next);
                }
            }
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn gray_settings_ui_load() {
    if let Some(preset) = active_preset(1) {
        apply(from_bytes(preset.gray));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_serialization_preserves_signed_deltas_and_legacy_bytes() {
        let mut profile = Profile {
            version: 3,
            tuning: DEFAULT_CONFIG,
            strength: 3,
            immediate: 0,
            holds_lo: 0x21,
            holds_hi: 0x84,
            adaptive: DEFAULT_ADAPTIVE,
        };
        profile.adaptive.return_delta = [-3, -2, -1, 0, 1, 3];
        let bytes = to_bytes(profile);
        assert_eq!(&bytes[26..32], &[253, 254, 255, 0, 1, 3]);
        assert_eq!(&bytes[22..24], &[0x21, 0x84]);
        assert_eq!(to_bytes(from_bytes(bytes)), bytes);
    }
}
