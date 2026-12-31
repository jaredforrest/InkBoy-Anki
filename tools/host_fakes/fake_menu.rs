//! Synchronous scripted menu callbacks used by isolated host scenarios.
use std::{
    ffi::{CStr, c_char},
    ptr,
};
type Text = *const c_char;
type Hook = unsafe extern "C" fn(Text, Text, *const Text, u32, *mut u32, *mut i32) -> i32;

#[unsafe(no_mangle)]
pub static mut fake_menu_hook: Option<Hook> = None;
#[unsafe(no_mangle)]
pub static mut fake_menu_notices: u32 = 0;
#[unsafe(no_mangle)]
pub static mut fake_menu_notice_title: [c_char; 64] = [0; 64];

#[unsafe(no_mangle)]
pub unsafe extern "C" fn menu_choose(
    title: Text,
    subtitle: Text,
    items: *const Text,
    count: u32,
    selected: *mut u32,
    direction: *mut i32,
) -> i32 {
    // SAFETY: The single fixture thread installs the callback before entering this menu.
    let Some(hook) = (unsafe { fake_menu_hook }) else {
        panic!("missing menu hook")
    };
    let labels: Vec<_> = (0..count as usize)
        // SAFETY: The caller supplies count NUL-terminated labels, including a terminator after any escape.
        .map(|i| unsafe {
            let label = *items.add(i);
            if *label == 27 { label.add(1) } else { label }
        })
        .collect();
    // SAFETY: The hook is synchronous. The label storage and caller-owned output pointers outlive the call.
    unsafe { hook(title, subtitle, labels.as_ptr(), count, selected, direction) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn menu_notice(title: Text, _: Text, _: Text) {
    // SAFETY: The notice ABI supplies a non-null, NUL-terminated title through this function.
    let bytes = unsafe { CStr::from_ptr(title) }.to_bytes();
    let len = bytes.len().min(63);
    // SAFETY: The fixture owns the destination exclusively. Leave one slot for the trailing NUL.
    unsafe {
        fake_menu_notices += 1;
        ptr::copy_nonoverlapping(title, (&raw mut fake_menu_notice_title).cast(), len);
        fake_menu_notice_title[len] = 0;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn menu_confirm(title: Text, question: Text, action: Text) -> bool {
    let items = [c"CANCEL".as_ptr(), action];
    let mut selected = 0;
    // SAFETY: Both labels and the selection slot live through menu_choose. Direction is optional.
    unsafe {
        menu_choose(
            title,
            question,
            items.as_ptr(),
            2,
            &mut selected,
            ptr::null_mut(),
        ) == 1
    }
}
