pub const BYTES: usize = 200 * 152 / 8;
pub fn draw(frame: &mut [u8; BYTES]) {
    let markers = [
        (8..30, 8..30),
        (174..192, 8..14),
        (186..192, 8..26),
        (8..14, 130..144),
        (8..26, 138..144),
        (180..192, 132..144),
    ];
    frame.fill(255);
    for y in 0..152 {
        for x in 0..200 {
            let edge = !(2..198).contains(&x) || !(2..150).contains(&y);
            let stripe = (60..140).contains(&x) && (72..80).contains(&y) && x / 8 % 2 == 0;
            if edge
                || stripe
                || markers
                    .iter()
                    .any(|(xs, ys)| xs.contains(&x) && ys.contains(&y))
            {
                frame[(y * 200 + x) / 8] &= !(0x80 >> (x % 8));
            }
        }
    }
}

#[test]
fn orientation_marks_and_stripes_match_original_wire_frame() {
    let mut frame = [0; BYTES];
    draw(&mut frame);
    let hash = frame.iter().fold(2166136261u32, |h, &b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    });
    assert_eq!(hash, 0xbf10807f);
}
