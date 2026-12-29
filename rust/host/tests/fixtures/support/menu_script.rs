//! One synchronous menu script per host scenario. Pop before calling the
//! handler so nested menus can run without borrowing the queue twice.
use crate::fake_menu::fake_menu_hook;
use std::{
    collections::VecDeque,
    ffi::{CStr, c_char},
    sync::Mutex,
};
type Text = *const c_char;
type Check = Box<dyn FnOnce(&str, &[&str], Option<u32>) + Send>;
struct Step {
    title: &'static str,
    choice: i32,
    direction: i32,
    check: Check,
}
static EVENTS: Mutex<VecDeque<Step>> = Mutex::new(VecDeque::new());

pub fn expect(
    title: &'static str,
    choice: i32,
    direction: i32,
    check: impl FnOnce(&str, &[&str], Option<u32>) + Send + 'static,
) {
    EVENTS.lock().unwrap().push_back(Step {
        title,
        choice,
        direction,
        check: Box::new(check),
    });
}
pub fn empty() -> bool {
    EVENTS.lock().unwrap().is_empty()
}
pub fn play(open: impl FnOnce()) {
    unsafe {
        fake_menu_hook = Some(scripted_menu);
    }
    open();
    assert!(empty(), "unconsumed menu steps");
}
unsafe extern "C" fn scripted_menu(
    title: Text,
    subtitle: Text,
    items: *const Text,
    count: u32,
    selected: *mut u32,
    direction: *mut i32,
) -> i32 {
    let title = unsafe { CStr::from_ptr(title) }.to_str().unwrap();
    let step = EVENTS
        .lock()
        .unwrap()
        .pop_front()
        .unwrap_or_else(|| panic!("unexpected {title}"));
    assert_eq!(title, step.title);
    let subtitle = if subtitle.is_null() {
        ""
    } else {
        unsafe { CStr::from_ptr(subtitle) }.to_str().unwrap()
    };
    let labels: Vec<_> = (0..count as usize)
        .map(|i| unsafe { CStr::from_ptr(*items.add(i)) }.to_str().unwrap())
        .collect();
    (step.check)(subtitle, &labels, unsafe { selected.as_ref() }.copied());
    if !direction.is_null() {
        unsafe {
            *direction = step.direction;
        }
    }
    step.choice
}
