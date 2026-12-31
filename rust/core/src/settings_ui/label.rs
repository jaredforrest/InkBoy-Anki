//! Fixed-size, NUL-terminated labels passed to the settings menus.
use core::{
    ffi::c_char,
    fmt::{self, Write},
};

pub(crate) struct Label {
    bytes: [u8; 40],
    used: usize,
}
impl Label {
    pub(crate) fn new() -> Self {
        Self {
            bytes: [0; 40],
            used: 0,
        }
    }
    pub(crate) fn ptr(&self) -> *const c_char {
        self.bytes.as_ptr().cast()
    }
}
impl Write for Label {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let length = text.len().min(39 - self.used);
        self.bytes[self.used..self.used + length].copy_from_slice(&text.as_bytes()[..length]);
        self.used += length;
        self.bytes[self.used] = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Label, Write};

    #[test]
    fn label_truncates_but_preserves_the_terminator() {
        let mut label = Label::new();
        assert_eq!(label.bytes[0], 0);
        label
            .write_str("01234567890123456789012345678901234567")
            .expect("format label");
        assert_eq!(label.bytes[38], 0);
        label.write_str("ABC").expect("format label");
        label.write_str("D").expect("format label");
        assert_eq!(&label.bytes[38..], &[b'A', 0]);
    }
}
