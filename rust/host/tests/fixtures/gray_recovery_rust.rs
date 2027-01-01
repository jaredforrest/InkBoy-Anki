//! Compare all returned masks before another frame can invalidate them.
use inkboy_core::{display_config::Recovery, gray_doses::Doses, gray_recovery::*};
use std::{cell::RefCell, ffi::c_void};

const BYTES: usize = 5760;
#[repr(align(4))]
#[derive(Clone, Copy)]
struct Frame([u8; BYTES]);

unsafe extern "C" {
    fn reference_create(input: *const u8, tuning: *const Recovery, refresh: bool) -> *mut c_void;
    fn reference_frame(handle: *mut c_void, input: *mut u8) -> bool;
    fn reference_destroy(handle: *mut c_void);
}

#[derive(Debug, PartialEq)]
struct Delivery {
    masks: [Option<Vec<u8>>; 4],
    tuning: [u8; 3],
}
thread_local! {static LAST:RefCell<Option<Delivery>>=const{RefCell::new(None)};}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fast_display_set_gray_doses(d: Doses) {
    let masks = [d.launched, d.released, d.returning[0], d.returning[1]].map(|mask| {
        // SAFETY: Each non-null dose plane spans BYTES and is copied before the callback returns.
        (!mask.is_null()).then(|| unsafe { std::slice::from_raw_parts(mask, BYTES) }.to_vec())
    });
    LAST.set(Some(Delivery {
        masks,
        tuning: [d.black, d.light_halves, d.dark_halves],
    }));
}

fn mutate(frame: usize, input: &mut Frame, state: &mut u32) {
    match frame % 300 {
        0 => input.0.fill(0xaa),
        125 => input.0.fill(0xff),
        140 | 150 => input.0.fill(0x55),
        _ if frame % 45 < 18 => {
            let y = (frame / 45) % 120;
            let x = ((frame % 45) * 2) % 35;
            for row in y..y + 16 {
                for col in x..x + 4 {
                    *state ^= *state << 13;
                    *state ^= *state >> 17;
                    *state ^= *state << 5;
                    input.0[row * 40 + col] = *state as u8;
                }
            }
        }
        _ => {}
    }
}

fn compare(variant: u8, state: &mut u32) {
    let mut input = Frame([0x55; BYTES]);
    let tuning = Recovery {
        black_pulses: 4,
        light_halves: 7,
        dark_halves: 3,
        groups: 2 << (variant % 4),
        tile_edge: if variant & 1 != 0 { 8 } else { 16 },
        keep_paths: variant & 2 != 0,
    };
    let refresh = variant & 4 != 0;
    // Each handle owns its own state, and both receive aligned copies of the same frame.
    // SAFETY: The reference receives live input storage and a borrowed tuning value.
    unsafe {
        let reference = reference_create(input.0.as_ptr(), &tuning, refresh);
        let rust = gray_recovery_create(input.0.as_ptr(), &tuning, refresh);
        assert!(!reference.is_null() && !rust.is_null());
        let mut launches = 0;
        for frame in 0..600 {
            mutate(frame, &mut input, state);
            let (mut a, mut b) = (input, input);
            let first = reference_frame(reference, a.0.as_mut_ptr());
            let expected = LAST.take().unwrap();
            let second = gray_recovery_frame(rust, b.0.as_mut_ptr());
            let actual = LAST.take().unwrap();
            assert_eq!(first, second);
            launches += i32::from(first);
            assert_eq!(a.0, b.0);
            assert_eq!(expected, actual);
            assert_eq!(
                actual.tuning,
                [tuning.black_pulses, tuning.light_halves, tuning.dark_halves]
            );
        }
        assert!(launches > 0);
        reference_destroy(reference);
        gray_recovery_destroy(rust);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut state = 421572;
    for variant in 0..8 {
        compare(variant, &mut state);
    }
    0
}
