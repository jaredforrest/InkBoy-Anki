use inkboy_core::gray_plan::Plan;

/// Allocate directly on the heap to avoid a frame-sized temporary on the test stack.
pub(super) fn new() -> Box<Plan> {
    // SAFETY: Plan contains integer arrays, bools, integer configuration and a nullable
    // history pointer. Zero initializes each field, with history disabled and no owner.
    unsafe { Box::<Plan>::new_zeroed().assume_init() }
}
