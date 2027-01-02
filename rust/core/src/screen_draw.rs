//! Monochrome firmware UI drawing with orientation-aware pixel placement.
use crate::frame::orientation_rotated;
use core::{
    ffi::{CStr, c_char},
    fmt::{self, Write},
    slice,
};
type Frame = [u8; 5000];
fn pixel(frame: &mut Frame, x: usize, y: usize, white: Option<bool>) {
    if x >= 200 || y >= 200 {
        return;
    }
    let (x, y) = if orientation_rotated() {
        (199 - x, 199 - y)
    } else {
        (x, y)
    };
    let byte = &mut frame[y * 25 + x / 8];
    let mask = 0x80 >> (x % 8);
    match white {
        Some(true) => *byte |= mask,
        Some(false) => *byte &= !mask,
        None => *byte ^= mask,
    }
}
fn black(frame: &mut Frame, x: usize, y: usize) {
    pixel(frame, x, y, Some(false));
}
fn invert_row(frame: &mut Frame, first: usize, last: usize) {
    for y in first..last {
        for x in 5..195 {
            pixel(frame, x, y, None);
        }
    }
}

mod controller;
mod hud;
mod menus;
mod text;

pub use controller::screen_draw_controller_status;
pub use hud::{screen_draw_fps, screen_draw_gray_motion_labels, screen_draw_hud};
pub use menus::{
    screen_draw_message, screen_draw_review_footer, screen_draw_rows, screen_draw_value_menu,
};
use text::{centered, message_lines, player_text, text_at};

fn square(frame: &mut Frame, x: usize, y: usize, size: usize, white: bool) {
    for dy in 0..size {
        for dx in 0..size {
            pixel(frame, x + dx, y + dy, Some(white));
        }
    }
}

unsafe fn bytes<'a>(text: *const c_char) -> &'a [u8] {
    if text.is_null() {
        &[]
    } else {
        // SAFETY: Rendering callers retain each non-null terminated label until the drawing routine returns.
        unsafe { CStr::from_ptr(text) }.to_bytes()
    }
}
unsafe fn frame<'a>(frame: *mut Frame) -> &'a mut Frame {
    // SAFETY: Only the display owner calls this helper with a complete initialized exclusive frame.
    unsafe { &mut *frame }
}
/// # Safety
/// Output must be exclusive and writable for a full frame. The returned borrow
/// cannot outlive the display owner's access to this storage.
unsafe fn clear_frame<'a>(output: *mut Frame, color: u8) -> &'a mut Frame {
    // SAFETY: Write every byte before constructing the exclusive reference, even for fresh storage.
    unsafe {
        core::ptr::write_bytes(output, color, 1);
        &mut *output
    }
}
struct Label {
    bytes: [u8; 64],
    length: usize,
}
impl Label {
    fn new() -> Self {
        Self {
            bytes: [0; 64],
            length: 0,
        }
    }
    fn text(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}
impl Write for Label {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if self.length + text.len() > 64 {
            return Err(fmt::Error);
        }
        self.bytes[self.length..self.length + text.len()].copy_from_slice(text.as_bytes());
        self.length += text.len();
        Ok(())
    }
}
