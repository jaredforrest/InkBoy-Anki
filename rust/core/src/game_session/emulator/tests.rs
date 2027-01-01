use super::*;

#[test]
fn frame_clock_preserves_fractional_ticks_across_long_sessions() {
    for frames in [0, 1, 30, 60, 60 * 60 * 24, u32::MAX] {
        let exact = i128::from(frames) * 70224 * 1_000_000 / 4194304;
        assert_eq!(i128::from(elapsed(frames)), exact);
    }
}

#[test]
fn skip_only_when_the_next_frame_can_serve_the_same_sample() {
    DEADLINE.with(|d| *d = 0);
    assert!(render_needed(0, 0, 0, 1));
    DEADLINE.with(|d| *d = IMAGE_PERIOD);
    assert!(render_needed(0, 0, 0, 0));
    assert!(render_needed(0, 1, IMAGE_PERIOD, 1));
    assert!(!render_needed(0, 0, 0, 2_000));
    assert!(render_needed(0, 0, 0, 16_000));
    // This frame would already miss the sample, so target the following slot.
    assert!(!render_needed(0, 1, 33_000, 2_000));
    DEADLINE.with(|d| *d = 0);
}
