use super::{
    Display, GRAY, LATEST, PACKED_BYTES, Probe, Profile, Status, TIMEOUT, check,
    fast_display_finish, fast_display_set_gray_game, fast_display_set_gray_immediate,
    fast_display_set_gray_strength, gb_video_convert_fast, gb_video_prepare_gray,
    latest_frame_acquire, now, patterns, ptr, report, screen_draw_gray_motion_labels,
    screen_draw_hud, screen_packed_image, screen_video, settings,
};

fn configure(motion: u8, freeze: Option<settings::Freeze>) -> Status {
    let mut p = Profile::inherited();
    if motion == b'u' {
        p.tuning.dose = [[0, 2, 4, 7], [4, 0, 2, 6], [4, 3, 0, 5], [7, 6, 3, 0]];
        p.adaptive.return_delta[3] = 0;
        p.adaptive.return_delta[2] = 0;
    }
    if let Some(f) = freeze {
        let mut index = 0;
        for (from, row) in p.tuning.dose.iter_mut().enumerate() {
            for (to, dose) in row.iter_mut().enumerate() {
                if from != to {
                    *dose = f.doses[index];
                    index += 1;
                }
            }
        }
        p.holds = f.holds.into();
        for (route, delta) in [1, 3, 2, 0, 5].into_iter().zip(f.deltas) {
            p.adaptive.return_delta[route] = delta;
        }
    }
    p.configure(true)?;
    check(fast_display_set_gray_strength(p.strength))?;
    check(fast_display_set_gray_immediate(p.immediate))
}

fn finish(d: &Display, motion: u8, mut next: i64) -> Status {
    if matches!(motion, b'u' | b'v') {
        let deadline = now() + 10_000_000;
        while d.pending() {
            if now() >= deadline {
                return Err(TIMEOUT);
            }
            d.wait(&mut next);
            d.update()?;
        }
    } else if motion != b'f' {
        // SAFETY: The current display and backing panel stay live while pending work finishes.
        check(unsafe { fast_display_finish(d.handle, d.panel) })?;
    }
    Ok(())
}

impl Probe {
    fn convert(&self, mode: u32, d: &Display, elapsed: i64, motion: u8) -> u32 {
        // SAFETY: The probe owns the packed draw buffer and reads emulator frames via the frame handoff.
        unsafe {
            let packed = screen_packed_image();
            if motion != 0 {
                let (_, x) = patterns::motion(elapsed / 1000 * 1000, motion == b'f');
                inkboy_core::gray_motion::gray_motion_render(packed.cast(), x);
            } else if self.bars {
                patterns::bars(&mut *packed.cast(), (elapsed / 400_000) as usize);
            } else {
                let source = latest_frame_acquire((&raw mut LATEST).cast());
                ptr::copy_nonoverlapping(source, packed, PACKED_BYTES);
            }
            if mode != GRAY {
                fast_display_set_gray_game(ptr::null());
                gb_video_convert_fast(screen_video(), packed, d.panel)
            } else {
                fast_display_set_gray_game(packed);
                gb_video_prepare_gray(screen_video(), packed, d.panel)
            }
        }
    }

    fn initialize(
        &self,
        d: &mut Display,
        mode: u32,
        motion: u8,
        freeze: Option<settings::Freeze>,
    ) -> Status {
        // SAFETY: The display pass exclusively owns the panel while drawing overlay labels.
        unsafe {
            if motion == 0 {
                screen_draw_hud(d.panel, 1);
            } else {
                screen_draw_gray_motion_labels(d.panel, 0, false);
            }
            // This static stripe measures how resting blacks hold up.
            for y in 0..200 {
                d.panel.add(y * 25).write_bytes(0, 2);
            }
        }
        self.convert(mode, d, 0, motion);
        if mode == GRAY {
            configure(motion, freeze)?;
        }
        d.start(mode)
    }

    pub(super) fn play(&self, mode: u32, motion: u8, freeze: Option<settings::Freeze>) {
        let mut d = Display::new();
        let mut status = self.initialize(&mut d, mode, motion, freeze);
        let duration = match motion {
            b'f' => 1_000_000 + 110 * 1_000_000 / 60,
            b'u' | b'v' => 6_800_000,
            0 => self.duration,
            _ => 20_000_000,
        };
        let start = now();
        let mut next = start;
        let (mut images, mut state, mut slots) = (0u32, 0, 0u32);
        while status.is_ok() && now() - start < duration {
            d.wait(&mut next);
            let elapsed = now() - start;
            if motion != 0 && motion != b'f' {
                let (label, _) = patterns::motion(elapsed, false);
                if label != state {
                    // SAFETY: The live panel belongs to this motion pass and the label is passed by value.
                    unsafe {
                        screen_draw_gray_motion_labels(d.panel, label, false);
                    }
                    state = label;
                }
            }
            images += u32::from(self.convert(mode, &d, elapsed, motion) != 0);
            slots += 1;
            status = d.update();
        }
        let elapsed = (now() - start).max(1) as f64;
        let error = status
            .and_then(|()| finish(&d, motion, next))
            .err()
            .unwrap_or(0);
        let off = d.close();
        let fps = f64::from(images) * 1e6 / elapsed;
        let rate = f64::from(slots) * 1e6 / elapsed;
        report(format_args!(
            "\r\nRUN DONE mode={mode} images={images} fps={fps:.1} slots={rate:.1}/s error={error} off={off}\r\n"
        ));
    }
}
