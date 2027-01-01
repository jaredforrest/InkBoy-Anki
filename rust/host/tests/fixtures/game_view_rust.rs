use inkboy_core::{game_view::*, viewport::View};

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut image = [0u8; 9000];
    let mut panel = [0u8; 5000];
    let mut second = [0u8; 5000];
    // SAFETY: Both panels and the packed image stay allocated and distinct
    // for the lifetime of the conversion cache.
    unsafe {
        game_view_reset();
        assert_eq!(
            game_view_prepare_gray(image.as_ptr(), panel.as_mut_ptr()),
            180
        );
        assert_eq!(
            game_view_convert_fast(image.as_ptr(), panel.as_mut_ptr()),
            180
        );
        assert!(panel[10 * 25..190 * 25].iter().all(|&v| v == 255));
        assert_eq!(
            game_view_convert_fast(image.as_ptr(), panel.as_mut_ptr()),
            0
        );
        assert_eq!(
            game_view_convert_fast(image.as_ptr(), second.as_mut_ptr()),
            180
        );
        assert_eq!(
            game_view_convert_fast(image.as_ptr(), second.as_mut_ptr()),
            0
        );
        shifted(&image, &mut second);
        image[0] = 255;
        assert_eq!(
            game_view_convert_fast(image.as_ptr(), panel.as_mut_ptr()),
            180
        );
        assert_eq!(
            game_view_convert_fast(image.as_ptr(), panel.as_mut_ptr()),
            0
        );
        image[50] = 255;
        assert_eq!(
            game_view_convert_fast(image.as_ptr(), panel.as_mut_ptr()),
            1
        );
        game_view_reset();
    }
    0
}
fn shifted(image: &[u8; 9000], panel: &mut [u8; 5000]) {
    let mut view = View {
        y: 0,
        ..inkboy_core::viewport::FILL
    };
    // SAFETY: The input and output arrays are disjoint and satisfy the 9000 and 5000 byte frame bounds.
    unsafe {
        assert_eq!(
            game_view_convert_fast_view(image.as_ptr(), panel.as_mut_ptr(), view),
            180
        );
        assert_eq!(
            game_view_convert_fast_view(image.as_ptr(), panel.as_mut_ptr(), view),
            0
        );
        view.height = 181;
        assert_eq!(
            game_view_convert_fast_view(image.as_ptr(), panel.as_mut_ptr(), view),
            0
        );
    }
}
