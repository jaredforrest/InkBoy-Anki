#[path = "support/display_preset/suite.rs"]
mod suite;
#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const std::ffi::c_char) -> i32 {
    assert_eq!(argc, 2);
    // SAFETY: The argument count guarantees a terminated preset scenario string at index one.
    let scenario = unsafe { std::ffi::CStr::from_ptr(*argv.add(1)) };
    suite::run(scenario.to_bytes(), false);
    0
}
