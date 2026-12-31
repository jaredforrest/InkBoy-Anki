use super::{
    Adaptive, Config, Display, GRAY, PIXELS, Profile, Status, check, fast_display_set_gray_config,
    fast_display_set_gray_game, gb_video_prepare_gray, now, patterns, pixels, ptr, report, reset,
    screen_video, settle,
};
fn white_columns(d: &Display, deadline: i64, mut config: Config) -> Status {
    for step in 0..10 {
        unsafe {
            patterns::whites(&mut *(&raw mut PIXELS), step);
        }
        if step == 0 {
            config.dose[0][3] = 12;
        } else if step > 1 {
            for row in &mut config.dose[..3] {
                row[3] = (step + 3) as u8;
            }
        }
        if step != 1 {
            check(unsafe { fast_display_set_gray_config(&config) })?;
        }
        let stage = match step {
            0 => "sources",
            1 => "w_to_k",
            _ => "white",
        };
        settle(d, format_args!("{stage}"), deadline)?;
    }
    Ok(())
}

pub(in super::super) fn whites(blank: bool) {
    let mut profile = Profile::inherited();
    profile.adaptive = Adaptive {
        history_mode: 0,
        weak_wl: 0,
        return_delta: [0; 6],
        reverse_percent: [0; 6],
    };
    let config = profile.configure(true);
    let mut d = reset(255, blank);
    if !blank {
        unsafe {
            gb_video_prepare_gray(screen_video(), pixels(), d.panel);
        }
    }
    let deadline = now() + 60_000_000;
    let result = config.and_then(|()| d.start(GRAY)).and_then(|()| {
        if blank {
            Ok(())
        } else {
            white_columns(&d, deadline, profile.tuning)
        }
    });
    let off = d.close();
    unsafe {
        fast_display_set_gray_game(ptr::null());
    }
    report(format_args!(
        "\r\nRUN DONE whites error={} off={off}\r\n",
        result.err().unwrap_or(0)
    ));
}
