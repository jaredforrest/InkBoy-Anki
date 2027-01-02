use inkboy_core::{frame::*, gray_motion::gray_motion_render, screen_draw::*};
type Frame = [u8; 5000];
type Packed = [u8; PACKED_BYTES];
const MAX_X: u32 = 160 - 12;

fn white(f: &Frame, x: usize, y: usize) -> u8 {
    (f[y * 25 + x / 8] >> (7 - x % 8)) & 1
}
fn shade(p: &Packed, x: usize, y: usize) -> u8 {
    (p[y * 40 + x / 4] >> ((x % 4) * 2)) & 3
}
fn menu(f: &mut Frame, selected: u32) {
    let items = [c"DISPLAY", c"CONTROLLER", c"SOUND", c"FPS"].map(|s| s.as_ptr());
    // SAFETY: All four terminated labels remain live through the full-frame draw.
    unsafe {
        screen_draw_rows(
            f,
            c"".as_ptr(),
            c"".as_ptr(),
            inkboy_core::menu_transfer::MenuRows::prefix(items.as_ptr(), 4),
            selected,
        )
    };
}

fn golden() -> u64 {
    let mut hash = 1469598103934665603u64;
    let mut add = |data: &[u8]| {
        for &b in data {
            hash = (hash ^ u64::from(b)).wrapping_mul(1099511628211);
        }
    };
    let mut f = [0; 5000];
    let two = [c"INCREASE".as_ptr(), c"DECREASE".as_ptr()];
    // SAFETY: The frame has 5000 bytes and the message and value choices are static C strings.
    unsafe {
        screen_draw_message(
            &mut f,
            c"TITLE".as_ptr(),
            c"LINE ONE 123".as_ptr(),
            c"LINE/TWO.".as_ptr(),
            c"FOOT".as_ptr(),
        );
        add(&f);
        for selected in 0..4 {
            menu(&mut f, selected);
            add(&f);
        }
        screen_draw_value_menu(&mut f, c"VALUE: 8".as_ptr(), two.as_ptr(), 1);
        add(&f);
        for status in 0..=6 {
            menu(&mut f, 0);
            screen_draw_controller_status(&mut f, status);
            add(&f);
        }
        for border in 0..4 {
            screen_draw_hud(&mut f, border);
            add(&f);
            screen_draw_fps(&mut f, 123, border);
            add(&f);
        }
        for state in 0..3 {
            screen_draw_gray_motion_labels(&mut f, state, state == 1);
            add(&f);
        }
        let mut packed = [0; PACKED_BYTES];
        for x in (0..=MAX_X).step_by(37) {
            gray_motion_render(&mut packed, x);
            add(&packed);
        }
    }
    hash
}

fn rotate(src: &Packed) -> Packed {
    let mut dst = [0; PACKED_BYTES];
    // SAFETY: The source and destination are distinct packed images with identical capacity.
    unsafe { orientation_rotate_packed(dst.as_mut_ptr(), src.as_ptr()) };
    dst
}
fn packed_rotation() {
    orientation_set(true);
    assert!(orientation_rotated());
    let mut plain = std::array::from_fn(|i| (i * 131 + 7) as u8);
    let turned = rotate(&plain);
    assert_eq!(rotate(&turned), plain);
    for y in 0..144 {
        for x in 0..160 {
            assert_eq!(shade(&turned, 159 - x, 143 - y), shade(&plain, x, y));
        }
    }
    plain.fill(0);
    plain[5 * 40 + 7] = 2 << 4;
    let turned = rotate(&plain);
    assert_eq!(shade(&turned, 159 - 30, 143 - 5), 2);
    assert_eq!(turned.iter().filter(|&&b| b != 0).count(), 1);
    let mut turned = [0; PACKED_BYTES];
    for x in (0..=MAX_X).step_by(11) {
        orientation_set(false);
        // SAFETY: The normal rendering destination is a complete exclusive frame.
        unsafe { gray_motion_render(&mut plain, x) };
        orientation_set(true);
        // SAFETY: The rotated draw has its own full-size frame distinct from the reference.
        unsafe { gray_motion_render(&mut turned, x) };
        assert_eq!(turned, rotate(&plain));
    }
    orientation_set(false);
}

fn primitives() {
    let mut a = [0; 5000];
    let mut b = [0; 5000];
    let mut mirror = |draw: &dyn Fn(&mut Frame)| {
        draw(&mut a);
        orientation_set(true);
        draw(&mut b);
        orientation_set(false);
        for y in 0..200 {
            for x in 0..200 {
                assert_eq!(white(&a, x, y), white(&b, 199 - x, 199 - y));
            }
        }
    };
    // SAFETY: Each mirror callback receives a fresh mutable frame and borrows only static labels.
    unsafe {
        for border in 0..4 {
            mirror(&|f| screen_draw_hud(f, border));
            mirror(&|f| screen_draw_fps(f, 123, border));
        }
        mirror(&|f| menu(f, 2));
        mirror(&|f| {
            screen_draw_message(
                f,
                c"T".as_ptr(),
                c"ONE".as_ptr(),
                c"TWO".as_ptr(),
                c"FOOT".as_ptr(),
            )
        });
        mirror(&|f| screen_draw_controller_status(f, 6));
        mirror(&|f| screen_draw_gray_motion_labels(f, 1, false));
    }
}

fn highlight_and_fps() {
    let (mut a, mut b, mut t) = ([0; 5000], [0; 5000], [0; 5000]);
    menu(&mut a, 0);
    menu(&mut b, 1);
    orientation_set(true);
    menu(&mut t, 0);
    let y = (200 - 4 * 28) / 2 + 8;
    for x in 5..195 {
        assert_ne!(white(&a, x, y), white(&b, x, y));
        assert_eq!(white(&t, 199 - x, 199 - y), white(&a, x, y));
    }
    assert_eq!(white(&a, 2, y), 1);
    assert_eq!(white(&t, 197, 199 - y), 1);
    t.fill(0);
    // SAFETY: The rotated overlay writes into a complete 200 by 200 bit plane.
    unsafe { screen_draw_fps(&mut t, 123, 2) };
    for x in 0..200 {
        assert_eq!(white(&t, x, 0), 1);
        assert_eq!(white(&t, x, 199), 0);
    }
    orientation_set(false);
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    assert!(!orientation_rotated());
    assert_eq!(golden(), 0xbdfde6318285f2db);
    packed_rotation();
    primitives();
    highlight_and_fps();
    0
}
