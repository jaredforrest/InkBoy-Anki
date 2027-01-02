use super::{CStr, Write, c_char, c_int, fmt, menu_select_rows};

pub(super) struct Label {
    bytes: [u8; 40],
    used: usize,
}
impl Label {
    pub(super) fn new() -> Self {
        Self {
            bytes: [0; 40],
            used: 0,
        }
    }
    pub(super) fn ptr(&self) -> *const c_char {
        self.bytes.as_ptr().cast()
    }
}
impl Write for Label {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let len = text.len().min(39 - self.used);
        self.bytes[self.used..self.used + len].copy_from_slice(&text.as_bytes()[..len]);
        self.used += len;
        self.bytes[self.used] = 0;
        Ok(())
    }
}
pub(super) fn choose(
    title: &CStr,
    subtitle: &CStr,
    items: &[*const c_char],
    selected: &mut u32,
    direction: &mut c_int,
) -> c_int {
    // SAFETY: The callers retain terminated labels for each item and pass distinct selection outputs.
    unsafe {
        menu_select_rows(
            title.as_ptr(),
            subtitle.as_ptr(),
            crate::menu_transfer::MenuRows::prefix(items.as_ptr(), items.len() as u32),
            selected,
            direction,
        )
    }
}
