//! One synchronous menu script per host scenario. Pop before calling the
//! handler so nested menus can run without borrowing the queue twice.
use crate::fake_menu::SCRIPT;
use std::{collections::VecDeque, ffi::CStr, sync::Mutex};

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
    SCRIPT.set(Some(scripted_menu));
    open();
    assert!(empty(), "unconsumed menu steps");
}
fn scripted_menu(
    title: &CStr,
    subtitle: Option<&CStr>,
    items: &[&CStr],
    selected: Option<u32>,
) -> (i32, Option<i32>) {
    let title = title.to_str().unwrap();
    let step = EVENTS
        .lock()
        .unwrap()
        .pop_front()
        .unwrap_or_else(|| panic!("unexpected {title}"));
    assert_eq!(title, step.title);
    let subtitle = subtitle.map_or("", |text| text.to_str().unwrap());
    let labels: Vec<_> = items.iter().map(|item| item.to_str().unwrap()).collect();
    (step.check)(subtitle, &labels, selected);
    (step.choice, Some(step.direction))
}
