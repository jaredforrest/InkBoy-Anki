use super::{CACHE_STATE, Cache, CacheKey, FILL, HEIGHT, Mode, ROW, View, slice};

const fn dither_lookup() -> [[u8; 256]; 4] {
    let bayer = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let threshold = [0, 5, 11, 16];
    let mut table = [[0; 256]; 4];
    let mut y = 0;
    while y < 4 {
        let mut byte = 0;
        while byte < 256 {
            let mut x = 0;
            while x < 4 {
                if bayer[y][x] >= threshold[(byte >> (x * 2)) & 3] {
                    table[y][byte] |= 8 >> x;
                }
                x += 1;
            }
            byte += 1;
        }
        y += 1;
    }
    table
}
static LOOKUP: [[u8; 256]; 4] = dither_lookup();

fn convert(cache: &mut Cache, image: &[u8], panel: &mut [u8; 5000], view: View, mode: Mode) -> u32 {
    let height = usize::from(view.height);
    let start = usize::from(view.y) * 25;
    let key = CacheKey {
        mode,
        view,
        panel_address: panel.as_ptr() as usize,
    };
    cache.allocate();
    let mut rows = 0;
    for (y, line) in image.as_chunks::<ROW>().0.iter().take(height).enumerate() {
        let changed = cache.row_changed(key, y, line);
        rows += u32::from(changed);
        if changed && mode == Mode::Dither {
            let dest = &mut panel[start + y * 25..start + (y + 1) * 25];
            let map = &LOOKUP[y & 3];
            for (out, pair) in dest.iter_mut().zip(line.as_chunks::<2>().0) {
                *out = (map[pair[0] as usize] << 4) | map[pair[1] as usize];
            }
        }
    }
    if mode == Mode::Gray {
        panel[start..start + height * 25].fill(0);
    }
    cache.key = Some(key);
    rows
}

unsafe fn convert_ffi(image: *const u8, panel: *mut u8, view: View, mode: Mode) -> u32 {
    if image.is_null()
        || panel.is_null()
        || view.x != 0
        || view.width != 200
        || usize::from(view.height) > HEIGHT
        || u16::from(view.y) + u16::from(view.height) > 200
    {
        return 0;
    }
    let Some(mut state) = CACHE_STATE.try_lock() else {
        return 0;
    };
    // SAFETY: The C caller supplies separate, valid buffers of the declared size.
    let image = unsafe { slice::from_raw_parts(image, usize::from(view.height) * ROW) };
    let panel = unsafe { &mut *panel.cast::<[u8; 5000]>() };
    convert(&mut state, image, panel, view, mode)
}

/// # Safety
/// image is a scaled frame and panel is a distinct writable 5000-byte frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_view_convert_fast_view(
    image: *const u8,
    panel: *mut u8,
    view: View,
) -> u32 {
    // SAFETY: The caller supplies a scaled image and an independent panel for this dither conversion.
    unsafe { convert_ffi(image, panel, view, Mode::Dither) }
}

/// # Safety
/// image is a scaled frame and panel is a distinct writable 5000-byte frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_view_convert_fast(image: *const u8, panel: *mut u8) -> u32 {
    // SAFETY: FILL uses the same source and destination capacities required by the caller contract.
    unsafe { game_view_convert_fast_view(image, panel, FILL) }
}

/// # Safety
/// image is a scaled frame and panel is a distinct writable 5000-byte frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_view_prepare_gray_view(
    image: *const u8,
    panel: *mut u8,
    view: View,
) -> u32 {
    // SAFETY: The grayscale converter borrows the scaled input separately from the complete writable panel.
    unsafe { convert_ffi(image, panel, view, Mode::Gray) }
}

/// # Safety
/// image is a scaled frame and panel is a distinct writable 5000-byte frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_view_prepare_gray(image: *const u8, panel: *mut u8) -> u32 {
    // SAFETY: The fixed fill rectangle lies inside the caller-provided panel and uses the scaled input.
    unsafe { game_view_prepare_gray_view(image, panel, FILL) }
}
