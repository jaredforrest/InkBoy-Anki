use super::{ENTRY, Font, HEADER, SEEK_SET, Surface, advance, c_long, fseek, slice, word};
impl Font {
    fn find(&self, code: u32) -> Option<&[u8]> {
        if self.index.is_null() {
            return None;
        }
        // SAFETY: open validated count sorted entries in this allocation. The borrow prevents close or reload.
        let index = unsafe { slice::from_raw_parts(self.index, self.count as usize * ENTRY) };
        let (mut low, mut high) = (0, self.count as usize);
        while low < high {
            let middle = low + (high - low) / 2;
            let entry = &index[middle * ENTRY..(middle + 1) * ENTRY];
            match word(entry).cmp(&code) {
                core::cmp::Ordering::Equal => return Some(entry),
                core::cmp::Ordering::Less => low = middle + 1,
                core::cmp::Ordering::Greater => high = middle,
            }
        }
        if code == u32::from(b'?') {
            None
        } else {
            self.find(u32::from(b'?'))
        }
    }

    pub(crate) fn width(&self, text: &[u32]) -> u32 {
        text.iter()
            .filter_map(|&code| self.find(code))
            .fold(0u32, |width, entry| width.wrapping_add(advance(entry)))
    }

    pub(crate) fn draw(&self, frame: &mut Surface, mut x: i32, y: i32, text: &[u32]) -> bool {
        if self.file.is_null() || self.index.is_null() {
            return false;
        }
        for &code in text {
            let Some(entry) = self.find(code) else {
                return false;
            };
            if !self.draw_glyph(frame, x, y, entry) {
                return false;
            }
            x = x.saturating_add(advance(entry) as i32);
        }
        true
    }

    fn draw_glyph(&self, frame: &mut Surface, x: i32, y: i32, entry: &[u8]) -> bool {
        let (width, height) = (entry[10] as usize, entry[11] as usize);
        let two_bit = entry[14] != 0;
        let stride = width.div_ceil(if two_bit { 4 } else { 8 });
        let offset = HEADER + self.count as usize * ENTRY + word(&entry[4..]) as usize;
        // SAFETY: the validated glyph offset fits the open file length returned by ftell, including the header.
        if unsafe { fseek(self.file, offset as c_long, SEEK_SET) } != 0 {
            return false;
        }
        // IBF widths are u8. Reuse one maximum-width row of scratch
        // space for several narrow rows, without reading into the next glyph.
        let mut batch = [0; 64];
        let rows = batch.len() / stride.max(1);
        for row in 0..height {
            let slot = row % rows;
            if slot == 0 && !self.read(&mut batch[..rows.min(height - row) * stride]) {
                return false;
            }
            let bits = &batch[slot * stride..][..stride];
            for col in 0..width {
                let ink = if two_bit {
                    (bits[col / 4] >> (2 * (col % 4))) & 3
                } else if bits[col / 8] & (0x80 >> (col % 8)) == 0 {
                    3
                } else {
                    0
                };
                if ink != 0 {
                    let px = x.saturating_add(i32::from(entry[12] as i8) + col as i32);
                    let py = y.saturating_add(i32::from(entry[13] as i8) + row as i32);
                    if (0..200).contains(&px) && (0..176).contains(&py) {
                        frame.ink(px as usize, py as usize, ink);
                    }
                }
            }
        }
        true
    }
}
