use super::{
    Adaptive, Config, Display, GRAY, PACKED_BYTES, Profile, Status, TIMEOUT, check,
    fast_display_gray_last_scans, fast_display_set_gray_adaptive, fast_display_set_gray_config,
    fast_display_set_gray_game, fast_display_set_gray_holds, gb_video_prepare_gray, line, now,
    patterns, ptr, report, say, screen_video, settings,
};
use settings::Calibration;

static mut PIXELS: patterns::Pixels = [0; PACKED_BYTES];
fn pixels() -> *mut u8 {
    (&raw mut PIXELS).cast()
}

fn reset(fill: u8, blank: bool) -> Display {
    let d = Display::new();
    // SAFETY: The calibration owner supplies a 5000-byte panel and a separate PACKED_BYTES scratch image.
    unsafe {
        d.panel.write_bytes(fill, 5000);
        pixels().write_bytes(255, PACKED_BYTES);
        fast_display_set_gray_game(if blank { ptr::null() } else { pixels() });
    }
    d
}

fn settle(d: &Display, stage: core::fmt::Arguments<'_>, deadline: i64) -> Status {
    // SAFETY: Video, packed pixels and panel are distinct buffers retained by the calibration pass.
    unsafe {
        gb_video_prepare_gray(screen_video(), pixels(), d.panel);
    }
    let (mut updates, mut scans, mut next) = (0, 0, 0);
    loop {
        if now() >= deadline || updates >= 120 {
            return Err(TIMEOUT);
        }
        d.wait(&mut next);
        d.update()?;
        scans += fast_display_gray_last_scans();
        updates += 1;
        if !d.pending() {
            break;
        }
    }
    report(format_args!(
        "\r\nCAL_STAGE {stage} updates={updates} scans={scans}\r\n"
    ));
    Ok(())
}

fn paint(phase: usize, columns: Option<usize>) {
    // The display task owns PIXELS. The planner borrows it only during updates.
    // SAFETY: Only the calibration task draws this grid into the static pixel workspace.
    unsafe {
        patterns::grid(&mut *(&raw mut PIXELS), phase, columns);
    }
}
fn matched(d: &Display, deadline: i64) -> Status {
    for (phase, name) in [
        "matched_sources_and_controls",
        "matched_intermediates",
        "matched_targets",
    ]
    .into_iter()
    .enumerate()
    {
        paint(phase, None);
        settle(d, format_args!("{name}"), deadline)?;
    }
    Ok(())
}

fn apply(config: &mut Config, doses: [u8; 6]) {
    for ((from, to), dose) in [(0, 1), (0, 2), (3, 1), (3, 2), (1, 2), (2, 1)]
        .into_iter()
        .zip(doses)
    {
        config.dose[from][to] = dose;
    }
}

fn columns(d: &Display, deadline: i64, mut tuning: Config, args: &Calibration) -> Status {
    paint(0, Some(0));
    settle(d, format_args!("sources"), deadline)?;
    for (phase, name) in [(1, "direct"), (3, "return")] {
        if phase == 3 {
            paint(2, Some(6));
            settle(d, format_args!("reversal_sources"), deadline)?;
        }
        for (idx, offset) in args.offsets().into_iter().enumerate() {
            let col = idx + 1;
            let doses = args.shifted(offset);
            apply(&mut tuning, doses);
            // SAFETY: The display copies the current tuning before this iteration exits.
            check(unsafe { fast_display_set_gray_config(&tuning) })?;
            paint(phase, Some(if args.span == 0 { 6 } else { col }));
            let [bd, bl, wd, wl, dl, ld] = doses;
            settle(
                d,
                format_args!(
                    "{name}_{col} offset={offset} BD={bd} BL={bl} WD={wd} WL={wl} DL={dl} LD={ld}"
                ),
                deadline,
            )?;
            if args.span == 0 {
                break;
            }
        }
    }
    Ok(())
}

fn run(args: Calibration, is_match: bool, vcom: u8) {
    let mut profile = Profile::inherited();
    apply(&mut profile.tuning, args.doses);
    profile.holds = args.holds.into();
    if let Some(deltas) = args.deltas {
        for (route, delta) in [1, 3, 2, 0].into_iter().zip(deltas) {
            profile.adaptive.return_delta[route] = delta;
        }
    }
    let config = profile.configure(is_match);
    let mut d = reset(0, false);
    let deadline = now() + 120_000_000;
    let ready = config.and_then(|()| d.start(GRAY));
    let [bd, bl, wd, wl, dl, ld] = args.doses;
    report(format_args!(
        "\r\nCAL_BEGIN BD={bd} BL={bl} WD={wd} WL={wl} DL={dl} LD={ld} HOLD={} SPAN={} VCOM_CHOICE={vcom}\r\n",
        args.holds, args.span
    ));
    if is_match {
        let [lkl, dkd, dwd, lwl, ..] = profile.adaptive.return_delta;
        report(format_args!(
            "\r\nMATCH_DELTAS DKD={dkd} LWL={lwl} DWD={dwd} LKL={lkl}\r\n"
        ));
    }
    let result = ready.and_then(|()| {
        if is_match {
            matched(&d, deadline)
        } else {
            columns(&d, deadline, profile.tuning, &args)
        }
    });
    // Preserve the settled grayscale result without another full refresh.
    let off = d.close();
    let defaults = Profile::inherited();
    // SAFETY: The calibration owner detaches the image and keeps defaults live through configuration.
    unsafe {
        fast_display_set_gray_game(ptr::null());
        if is_match {
            fast_display_set_gray_adaptive(&defaults.adaptive);
        }
        fast_display_set_gray_config(&defaults.tuning);
    }
    fast_display_set_gray_holds(defaults.holds);
    report(format_args!(
        "\r\nCAL_DONE error={} off={off}\r\n",
        result.err().unwrap_or(0)
    ));
}

pub(super) fn command(is_match: bool, vcom: u8) {
    say(if is_match {
        "\r\nMATCH_INPUT: BD BL WD WL DL LD HOLD 0 [DKD LWL DWD LKL] (decimal)\r\n"
    } else {
        "\r\nCAL_INPUT: BD BL WD WL DL LD HOLD SPAN (decimal)\r\n"
    });
    let mut buf = [0; 95];
    let Some(input) = line(&mut buf, 10) else {
        return;
    };
    if let Some(args) = Calibration::parse(input, is_match).filter(|_| input.len() < 95) {
        run(args, is_match, vcom);
    } else {
        say("\r\nCAL_INVALID\r\n");
    }
}

mod whites;
pub(super) use whites::whites;
