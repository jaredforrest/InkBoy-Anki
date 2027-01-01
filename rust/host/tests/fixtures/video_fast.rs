//! Compare the pinned emulator's optimized and scalar conversion paths.
type Packed = [u8; 5760];
type Panel = [u8; 5000];
#[repr(C)]
struct Video {
    previous: Packed,
    valid: bool,
}
impl Video {
    fn new() -> Self {
        Self {
            previous: [0; 5760],
            valid: false,
        }
    }
}
unsafe extern "C" {
    fn gb_video_convert(video: *mut Video, packed: *const u8, panel: *mut u8) -> u32;
    fn gb_video_convert_fast(video: *mut Video, packed: *const u8, panel: *mut u8) -> u32;
    fn gb_video_prepare_gray(video: *mut Video, packed: *const u8, panel: *mut u8) -> u32;
}

fn gray_preparation(packed: &mut Packed, mut random: impl FnMut() -> u8) {
    let mut gray = Video::new();
    let mut clean = [0; 5000];
    // SAFETY: The typed packed input and output arrays are separate from the owned video state.
    let mut prepare = |image: &Packed, frame: &mut Panel| unsafe {
        gb_video_prepare_gray(&mut gray, image.as_ptr(), frame.as_mut_ptr())
    };
    for value in 0..=255 {
        clean.fill_with(&mut random);
        let before = clean;
        packed.fill(value);
        assert_eq!(prepare(packed, &mut clean), 144);
        for y in 0..200 {
            for x in 0..200 {
                let i = y * 25 + x / 8;
                let bit = 128 >> (x % 8);
                let expected = if (28..172).contains(&y) && (20..180).contains(&x) {
                    0
                } else {
                    before[i] & bit
                };
                assert_eq!(clean[i] & bit, expected);
            }
        }
        assert_eq!(prepare(packed, &mut clean), 0);
    }
    packed[3 * 40] ^= 1;
    assert_eq!(prepare(packed, &mut clean), 1);
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut seed = 1u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 24) as u8
    };
    let mut old: Panel = std::array::from_fn(|_| random());
    let mut fast = old;
    let (mut a, mut b) = (Video::new(), Video::new());
    let mut packed = [0; 5760];
    for value in 0..=255 {
        packed.fill(value);
        // SAFETY: Each converter gets independent mutable state and a complete output frame.
        unsafe {
            assert_eq!(
                gb_video_convert(&mut a, packed.as_ptr(), old.as_mut_ptr()),
                gb_video_convert_fast(&mut b, packed.as_ptr(), fast.as_mut_ptr())
            );
            assert_eq!(old, fast);
            assert_eq!(a.previous, b.previous);
            assert_eq!(
                gb_video_convert_fast(&mut b, packed.as_ptr(), fast.as_mut_ptr()),
                0
            );
        }
    }
    gray_preparation(&mut packed, &mut random);
    for frame in 0..100 {
        for row in packed.chunks_exact_mut(40) {
            if random() % 3 != 0 {
                row.fill_with(&mut random);
            }
        }
        if frame % 7 == 0 {
            a.valid = false;
            b.valid = false;
        }
        // SAFETY: Both paths read the same live packed image and write into separate panels.
        unsafe {
            assert_eq!(
                gb_video_convert(&mut a, packed.as_ptr(), old.as_mut_ptr()),
                gb_video_convert_fast(&mut b, packed.as_ptr(), fast.as_mut_ptr())
            );
        }
        assert_eq!(old, fast);
    }
    0
}
