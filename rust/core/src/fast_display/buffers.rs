use super::{Adaptive, Doses, FRAME, UnsafeCell, ptr};
#[repr(align(4))]
pub(super) struct FrameBuffer(UnsafeCell<[u8; FRAME]>);

// SAFETY: The display state guard serializes all access. The hardware and
// parallel worker receive raw pointers, and their completion is joined before
// a buffer can be reused. No references to individual DMA buffers escape.
unsafe impl Sync for FrameBuffer {}

impl FrameBuffer {
    const fn new() -> Self {
        Self(UnsafeCell::new([0; FRAME]))
    }
    pub(super) fn as_ptr(&self) -> *mut u8 {
        self.0.get().cast()
    }
}
pub(super) static PREVIOUS: FrameBuffer = FrameBuffer::new();
pub(super) static BLACK: FrameBuffer = FrameBuffer::new();
pub(super) static WHITE: FrameBuffer = FrameBuffer::new();
pub(super) static FOLLOW_BLACK: FrameBuffer = FrameBuffer::new();
pub(super) static FOLLOW_WHITE: FrameBuffer = FrameBuffer::new();
pub(super) const EMPTY_DOSES: Doses = Doses {
    launched: ptr::null(),
    released: ptr::null(),
    returning: [ptr::null(); 2],
    black: 0,
    light_halves: 0,
    dark_halves: 0,
};
pub(super) const DEFAULT_ADAPTIVE: Adaptive = if cfg!(feature = "gdem") {
    Adaptive {
        history_mode: 3,
        weak_wl: 0,
        return_delta: [-2, -1, 0, 0, 0, -1],
        reverse_percent: [150, 0, 150, 200, 0, 0],
    }
} else {
    Adaptive {
        history_mode: 3,
        weak_wl: 0,
        return_delta: [-1, 0, 0, 0, 0, 0],
        reverse_percent: [150, 0, 0, 0, 0, 0],
    }
};
