//! Validate the standalone game probe without powering any display.
#[path = "../../ffi/src/platform/probe/patterns.rs"]
mod patterns;
#[path = "../../ffi/src/platform/probe/settings.rs"]
mod settings;
use settings::{Calibration, Freeze};

#[test]
fn legacy_calibration_grid_and_bars() {
    let mut pixels = [0; 5760];
    let mut hash = 2166136261u32;
    let mut capture = |image: &[u8]| {
        for byte in image {
            hash = (hash ^ u32::from(*byte)).wrapping_mul(16777619);
        }
    };
    for phase in 0..4 {
        for columns in 0..=6 {
            patterns::grid(&mut pixels, phase, Some(columns));
            capture(&pixels);
        }
    }
    for phase in 0..3 {
        patterns::grid(&mut pixels, phase, None);
        capture(&pixels);
    }
    for step in 0..14 {
        patterns::bars(&mut pixels, step);
        capture(&pixels);
    }
    // Original gdem_probe.c and gdem_patches_impl.h from 534983f.
    assert_eq!(hash, 0xe15fdc45);
}
#[test]
fn white_columns_keep_controls_and_reverse_last_row() {
    let mut pixels = [0; 5760];
    patterns::whites(&mut pixels, 0);
    for row in 0..4 {
        assert_eq!(pixels[row * 1440], 255 - 85 * (row as u8));
    }
    patterns::whites(&mut pixels, 1);
    assert!(pixels[4320..].iter().all(|&v| v == 255));
    for col in 1..=8 {
        patterns::whites(&mut pixels, col + 1);
        for row in pixels.chunks_exact(40) {
            assert!(row[..col * 5].iter().all(|&v| v == 0));
            assert!(row[col * 5..].iter().all(|&v| v != 0));
        }
    }
}
#[test]
fn motion_lead_travel_hold_restart_and_freeze() {
    for (us, want) in [
        (999_999, (0, 0)),
        (1_000_000, (1, 0)),
        (3_500_000, (1, 74)),
        (6_000_000, (2, 148)),
        (7_000_000, (1, 0)),
    ] {
        assert_eq!(patterns::motion(us, false), want);
    }
    assert_eq!(patterns::motion(2_000_000, true), (0, 60));
    assert_eq!(patterns::motion(3_000_000, true), (0, 110));
}
#[test]
fn clocks_preserve_phase_and_long_run_fraction() {
    for n in [0, 1, 60, 1_000_000, u32::MAX] {
        let us = i128::from(n) * 70224 * 1_000_000 / 4194304;
        assert_eq!(i128::from(patterns::frame_time(n)), us);
    }
    assert_eq!(patterns::next_image(0, 1), 33_335);
    assert_eq!(patterns::next_image(777, 444), 777);
    assert_eq!(patterns::next_image(1, 67_000), 100_003);
}
#[test]
fn calibration_and_matched_bounds() {
    let input = b"1 2 3 4 5 12 65535 2";
    let c = Calibration::parse(input, false).unwrap();
    assert_eq!(c.holds, 65535);
    assert_eq!(c.offsets(), [-2, -1, 0, 0, 1, 2]);
    assert_eq!(c.shifted(-2), [1, 1, 1, 2, 3, 10]);
    assert_eq!(c.shifted(2), [3, 4, 5, 6, 7, 12]);
    assert!(Calibration::parse(input, true).is_none());
    let matched = b"1 2 3 4 5 12 65535 0 -3 -2 0 3";
    assert_eq!(
        Calibration::parse(matched, true).unwrap().deltas,
        Some([-3, -2, 0, 3])
    );
    assert!(Calibration::parse(matched, false).is_none());
    for bad in [
        "0 2 3 4 5 6 65535 0",
        "1 2 3 4 5 13 65535 0",
        "1 2 3 4 5 6 1 0",
        "1 2 3 4 5 6 65535 0 -4 0 0 0",
        "1 2 3 4 5 6 65535 0 0 0 0",
        "1 2 3 4 5 6 65535 0 0 0 0 0 x",
    ] {
        assert!(Calibration::parse(bad.as_bytes(), true).is_none());
    }
}
#[test]
fn freeze_accepts_exactly_one_complete_bounded_profile() {
    let args = b"65535 1 2 3 4 5 6 7 8 9 10 11 12 -2 -1 0 1 2";
    let f = Freeze::parse(args).unwrap();
    assert_eq!(f.holds, 65535);
    assert_eq!(f.doses[11], 12);
    assert_eq!(f.deltas, [-2, -1, 0, 1, 2]);
    assert!(Freeze::parse(&args[..args.len() - 1]).is_none());
    assert!(Freeze::parse(b"65535 257 2 3 4 5 6 7 8 9 10 11 12 -2 -1 0 1 2").is_none());
}
