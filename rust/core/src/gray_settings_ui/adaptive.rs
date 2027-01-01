use super::{
    Adaptive, DEFAULT_ADAPTIVE, Label, Write, adaptive_save, c_int, choose, gray_profile_current,
    gray_settings_ui_transition_test, screen_failed, voltage_locked,
};

fn edit_route(route: usize, adaptive: Adaptive, choice: c_int, direction: c_int) {
    let gain = adaptive.reverse_percent[route];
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
    while !screen_failed() {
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
            // SAFETY: The settings menu retains exclusive display ownership throughout this transition test.
            unsafe {
                gray_settings_ui_transition_test();
            }
            continue;
        }
        edit_route(route, adaptive, choice, direction);
    }
}

fn edit_policy(adaptive: Adaptive, choice: c_int, direction: c_int) {
    let mut next = adaptive;
    if choice == 0 {
        next.history_mode = (next.history_mode + if direction > 0 { 1 } else { 3 }) % 4;
    } else if choice == 1 {
        if voltage_locked() {
            return;
        }
        next.weak_wl = (next.weak_wl + if direction > 0 { 1 } else { 2 }) % 3;
    } else {
        next = DEFAULT_ADAPTIVE;
    }
    if next != adaptive {
        adaptive_save(next);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn gray_adaptive_settings() {
    let modes = ["OFF", "RETURNS", "REVERSALS", "BOTH"];
    let strengths = ["NORMAL", "11V", "8.8V"];
    let mut selected = 0;
    while !screen_failed() {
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
            // SAFETY: The paused application yields its screen buffers to this synchronous sweep.
            unsafe {
                gray_settings_ui_transition_test();
            }
            continue;
        }
        edit_policy(adaptive, choice, direction);
    }
}
