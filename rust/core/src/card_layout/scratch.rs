//! Heap-backed layout text, sized to the number of simultaneous fields.
use super::Text;
use core::{ffi::c_void, ptr::NonNull};

unsafe extern "C" {
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
}

pub(super) struct Scratch<const N: usize>(NonNull<[Text; N]>);

impl<const N: usize> Scratch<N> {
    pub(super) fn new() -> Option<Self> {
        const { assert!(N > 0) };
        // SAFETY: calloc takes element counts and sizes. Text has ordinary integer
        // alignment, and a null allocation failure is rejected before use.
        let ptr = unsafe { calloc(N, size_of::<Text>()) };
        NonNull::new(ptr.cast()).map(Self)
    }

    pub(super) fn buffers(&mut self) -> &mut [Text; N] {
        // SAFETY: new allocated exactly N zeroed Text values (u32 array and usize).
        // The pointer stays private, and this mutable borrow excludes a second view or free.
        unsafe { self.0.as_mut() }
    }
}

impl<const N: usize> Drop for Scratch<N> {
    fn drop(&mut self) {
        // SAFETY: this non-copying owner holds the unchanged base returned by calloc.
        // Text contains no resources requiring destruction before the unique free.
        unsafe { free(self.0.as_ptr().cast()) };
    }
}
