use super::TRAVEL;

pub(super) fn motion(elapsed: i64) -> (u32, u32) {
    if elapsed < 1_000_000 {
        return (0, 0);
    }
    let phase = (elapsed - 1_000_000) % 6_000_000;
    if phase >= TRAVEL {
        (2, 148)
    } else {
        (1, (phase * 148 / TRAVEL) as u32)
    }
}
#[test]
fn sweep_boundaries() {
    assert_eq!(motion(999_999), (0, 0));
    assert_eq!(motion(1_000_000), (1, 0));
    assert_eq!(motion(3_500_000), (1, 74));
    assert_eq!(motion(5_999_999), (1, 147));
    assert_eq!(motion(6_000_000), (2, 148));
    assert_eq!(motion(7_000_000), (1, 0));
}
