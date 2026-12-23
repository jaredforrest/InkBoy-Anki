//! E-paper viewport scaling and ordered dithering of packed emulator frames.
//! The C ABI borrows complete frame buffers; conversion itself uses slices.
use crate::exclusive::Exclusive;
use core::{
    ffi::c_void,
    ptr::{self, NonNull},
    slice,
};
const ROW: usize = 50;
const HEIGHT: usize = 180;
const CACHE: usize = ROW * HEIGHT;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Dither,
    Gray,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CacheKey {
    mode: Mode,
    view: View,
    panel_address: usize,
}

struct Cache {
    previous: Option<NonNull<[u8; CACHE]>>,
    key: Option<CacheKey>,
}

// SAFETY: The cache owns its heap allocation exclusively, and is only accessed
// through CACHE_STATE's guard.
unsafe impl Send for Cache {}

impl Cache {
    const fn new() -> Self {
        Self {
            previous: None,
            key: None,
        }
    }

    fn allocate(&mut self) {
        if self.previous.is_some() {
            return;
        }
        // SAFETY: Both allocation calls return either null or CACHE writable bytes.
        let memory = unsafe {
            let preferred = heap_caps_malloc(CACHE, (1 << 10) | (1 << 2));
            if preferred.is_null() {
                heap_caps_malloc(CACHE, 1 << 2)
            } else {
                preferred
            }
        };
        if let Some(memory) = NonNull::new(memory.cast::<[u8; CACHE]>()) {
            // SAFETY: Initialize all bytes before forming a Rust reference.
            unsafe {
                ptr::write_bytes(memory.as_ptr().cast::<u8>(), 0, CACHE);
            }
            self.previous = Some(memory);
            self.key = None;
        }
    }

    fn row_changed(&mut self, key: CacheKey, y: usize, line: &[u8]) -> bool {
        let Some(mut previous) = self.previous else {
            return true;
        };
        // SAFETY: The cache owns the initialized allocation and the row fits.
        let old = &mut unsafe { previous.as_mut() }[y * ROW..(y + 1) * ROW];
        let changed = self.key != Some(key) || old != line;
        if changed {
            old.copy_from_slice(line);
        }
        changed
    }
}

impl Drop for Cache {
    fn drop(&mut self) {
        if let Some(previous) = self.previous {
            // SAFETY: The pointer is the live allocation owned by this cache.
            unsafe {
                heap_caps_free(previous.as_ptr().cast());
            }
        }
    }
}

static SCALED: Exclusive<[u8; CACHE]> = Exclusive::new([0; CACHE]);
static CACHE_STATE: Exclusive<Cache> = Exclusive::new(Cache::new());
use crate::viewport::{FILL, View};
unsafe extern "C" {
    fn heap_caps_malloc(size: usize, caps: u32) -> *mut c_void;
    fn heap_caps_free(memory: *mut c_void);
}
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

#[unsafe(no_mangle)]
pub extern "C" fn game_view_reset() {
    if let Some(mut state) = CACHE_STATE.try_lock() {
        state.key = None;
    }
}

fn scale(packed: &[u8; 5760], scaled: &mut [u8; CACHE]) {
    for y in 0..HEIGHT {
        let start = y * ROW;
        if y % 5 == 1 {
            scaled.copy_within(start - ROW..start, start);
            continue;
        }
        let source = y * 4 / 5 * 40;
        let src = &packed[source..source + 40];
        for (byte, output) in scaled[start..start + ROW].iter_mut().enumerate() {
            let mut value = 0;
            for pixel in 0..4 {
                let sx = (byte * 4 + pixel) * 4 / 5;
                value |= ((src[sx / 4] >> ((sx % 4) * 2)) & 3) << (pixel * 2);
            }
            *output = value;
        }
    }
}

/// # Safety
/// packed must point to a complete emulator frame. The returned buffer is
/// borrowed until the next scale call and must be used by the display task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_view_scale(packed: *const u8) -> *const u8 {
    let Some(mut state) = SCALED.try_lock() else {
        return ptr::null();
    };
    if packed.is_null() {
        return ptr::null();
    }
    // SAFETY: The caller supplies a complete frame.
    scale(unsafe { &*packed.cast::<[u8; 5760]>() }, &mut state);
    state.as_ptr()
}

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
    unsafe { convert_ffi(image, panel, view, Mode::Dither) }
}

/// # Safety
/// image is a scaled frame and panel is a distinct writable 5000-byte frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_view_convert_fast(image: *const u8, panel: *mut u8) -> u32 {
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
    unsafe { convert_ffi(image, panel, view, Mode::Gray) }
}

/// # Safety
/// image is a scaled frame and panel is a distinct writable 5000-byte frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_view_prepare_gray(image: *const u8, panel: *mut u8) -> u32 {
    unsafe { game_view_prepare_gray_view(image, panel, FILL) }
}
