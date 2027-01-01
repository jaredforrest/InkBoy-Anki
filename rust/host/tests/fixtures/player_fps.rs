use inkboy_core::{player_fps::*, screen_draw::screen_draw_fps};

fn timing() {
    let mut fps = PlayerFps::default();
    // SAFETY: The reset takes exclusive access to an initialized local FPS record.
    unsafe { player_fps_reset(&mut fps, 100_000) };
    for _ in 0..30 {
        player_fps_presented(&mut fps);
    }
    assert!(!player_fps_poll(&mut fps, 1_099_999));
    assert!(player_fps_poll(&mut fps, 1_100_000));
    assert_eq!(fps.tenths, 300);
    for _ in 0..30 {
        player_fps_presented(&mut fps);
    }
    assert!(!player_fps_poll(&mut fps, 2_100_000));
    for _ in 0..15 {
        player_fps_presented(&mut fps);
    }
    assert!(player_fps_poll(&mut fps, 3_600_000));
    assert_eq!(fps.tenths, 100);
    assert!(player_fps_poll(&mut fps, 4_600_000));
    assert_eq!(fps.tenths, 0);
    assert!(!player_fps_poll(&mut fps, 5_600_000));
    // SAFETY: The earlier polling calls have returned and fps remains exclusively owned.
    unsafe { player_fps_reset(&mut fps, 9_000_000) };
    assert_eq!((fps.frames, fps.tenths), (0, 0));
    for _ in 0..120 {
        player_fps_presented(&mut fps);
    }
    assert!(!player_fps_poll(&mut fps, 8_000_000));
    assert!(player_fps_poll(&mut fps, 10_000_000));
    assert_eq!(fps.tenths, 999);
}

fn draw(frame: &mut [u8; 5002], tenths: u32, border: u32) {
    // The 5,000-byte frame has one guard byte on each side.
    // SAFETY: Offset one leaves the full 5000-byte drawing region between the two guards.
    unsafe { screen_draw_fps(frame.as_mut_ptr().add(1).cast(), tenths, border) }
    assert_eq!((frame[0], frame[5001]), (0x35, 0x35));
}

fn overlay(border: u32) {
    let mut guarded = [0x35; 5002];
    let original = guarded;
    draw(&mut guarded, 298, border);
    let fill = border == 3;
    let top = if fill { 190 } else { 172 };
    let rows = if fill { 192..199 } else { 180..194 };
    assert_eq!(guarded[..1 + top * 25], original[..1 + top * 25]);
    let mut lit = 0;
    for y in top..200 {
        for x in 0..200 {
            let white = guarded[1 + y * 25 + x / 8] & (128 >> (x % 8)) != 0;
            if white == (border == 0) {
                assert!(rows.contains(&y));
                assert!(fill || (40..160).contains(&x));
                lit += 1;
            }
        }
    }
    assert!(lit > if fill { 20 } else { 100 });
    if border == 0 {
        let before = guarded;
        draw(&mut guarded, 298, border);
        assert_eq!(guarded, before);
        draw(&mut guarded, 0, border);
        assert_eq!(guarded[..1 + 172 * 25], before[..1 + 172 * 25]);
        assert_ne!(guarded[1 + 172 * 25..], before[1 + 172 * 25..]);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    timing();
    for border in [0, 1, 3] {
        overlay(border);
    }
    0
}
