use super::{
    CStr, ENTRY, Font, HEADER, SEEK_END, SEEK_SET, c_long, fopen, fread, fseek, ftell, malloc,
    slice, word,
};
impl Font {
    fn path(&self, size: u32) -> Option<[u8; 256]> {
        if self.directory.is_null() {
            return None;
        }
        // SAFETY: the constructor or FFI owner retains the non-null directory string until open finishes.
        let directory = unsafe { CStr::from_ptr(self.directory) }.to_bytes();
        let mut digits = [0u8; 10];
        let mut value = size;
        let mut cursor = digits.len();
        loop {
            cursor -= 1;
            digits[cursor] = b'0' + (value % 10) as u8;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        let parts = [directory, b"/font-", &digits[cursor..], b".ibf"];
        let mut path = [0u8; 256];
        let mut used = 0;
        for part in parts {
            if part.len() >= path.len() - used {
                return None;
            }
            path[used..used + part.len()].copy_from_slice(part);
            used += part.len();
        }
        Some(path)
    }

    pub(super) fn open_checked(&mut self, size: u32) -> bool {
        let Some(path) = self.path(size) else {
            return false;
        };
        // SAFETY: path reserves one trailing zero after the final extension and mode is static.
        self.file = unsafe { fopen(path.as_ptr().cast(), c"rb".as_ptr()) };
        if self.file.is_null() {
            return false;
        }
        // SAFETY: the binary stream just opened and the offset is relative to its end.
        if unsafe { fseek(self.file, 0, SEEK_END) } != 0 {
            return false;
        }
        // SAFETY: the end seek succeeded. The size check below also rejects ftell errors.
        self.file_size = unsafe { ftell(self.file) };
        let mut header = [0; HEADER];
        if self.file_size < HEADER as c_long
            // SAFETY: rewind the same open stream before reading the fixed-size header.
            || unsafe { fseek(self.file, 0, SEEK_SET) } != 0
            || !self.read(&mut header)
            || (header[..4] != *b"IBF1" && header[..4] != *b"IBF2")
            || word(&header[4..]) != size
        {
            return false;
        }
        self.count = word(&header[8..]);
        if !(1..=65536).contains(&self.count) {
            return false;
        }
        let bytes = self.count as usize * ENTRY;
        let Some(bitmap_bytes) = (self.file_size as usize).checked_sub(HEADER + bytes) else {
            return false;
        };
        // SAFETY: the validated entry count bounds this allocation to 65536 fixed-size records.
        self.index = unsafe { malloc(bytes) }.cast();
        if self.index.is_null() {
            return false;
        }
        // SAFETY: the allocation covers the entire index. A short read skips all index decoding.
        if unsafe { fread(self.index.cast(), 1, bytes, self.file) } != bytes {
            return false;
        }
        let two_bit = header[..4] == *b"IBF2";
        if !self.validate_index(bytes, bitmap_bytes, two_bit) {
            return false;
        }
        self.size = size;
        true
    }

    fn validate_index(&mut self, bytes: usize, bitmap_bytes: usize, two_bit: bool) -> bool {
        // SAFETY: open_checked read every byte of this exclusive allocation before validation.
        let index = unsafe { slice::from_raw_parts_mut(self.index, bytes) };
        let mut previous = None;
        for entry in index.as_chunks_mut::<ENTRY>().0 {
            // Cache the validated format in a reserved byte of the RAM index.
            // Never trust the file's reserved bytes or change the C Font ABI.
            entry[14] = u8::from(two_bit);
            let code = word(entry);
            if previous.is_some_and(|prev| code <= prev) {
                return false;
            }
            previous = Some(code);
            let length =
                (entry[10] as usize).div_ceil(if two_bit { 4 } else { 8 }) * entry[11] as usize;
            let offset = word(&entry[4..]) as usize;
            if offset > bitmap_bytes || length > bitmap_bytes - offset {
                return false;
            }
        }
        true
    }
}
