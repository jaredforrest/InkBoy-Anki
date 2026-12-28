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

mod conversion;
pub use conversion::{
    game_view_convert_fast, game_view_convert_fast_view, game_view_prepare_gray,
    game_view_prepare_gray_view,
};
