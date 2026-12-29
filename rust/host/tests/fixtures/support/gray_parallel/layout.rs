//! Switch between classic, fill, full-panel and rotated Anki layouts.
//! Returning to a binary menu retains the last actual game view.
use super::*;
impl Suite {
    fn view(&mut self, v: View) {
        self.old.plan.view = v;
        self.new.plan.view = v;
    }
    pub(super) fn set(&mut self, v: View, x: u8, y: u8, target: u8) {
        assert!(x >= v.x && x - v.x < v.width && y >= v.y && y - v.y < v.height);
        let col = x - v.x;
        let j = usize::from(y - v.y) * usize::from(v.width / 4) + usize::from(col / 4);
        let shift = (col % 4) * 2;
        self.game[j] = (self.game[j] & !(3 << shift)) | ((3 - target) << shift);
    }
    fn layout_delivery(&mut self, step: usize, v: View, on: bool, expected: View) {
        self.view(v);
        self.deliver(step, on, None);
        self.check_view(on, expected);
    }
    fn check_view(&self, on: bool, expected: View) {
        let v = self.old.plan.had_view;
        assert_eq!(self.old.plan.had_game, on);
        assert_eq!(if v.width == 0 { CLASSIC } else { v }, expected);
    }
    pub(super) fn layout(&mut self, base: usize) {
        self.reset(base % 5);
        self.view(CLASSIC);
        self.seed();
        self.set(CLASSIC, 20, 28, 3);
        self.set(CLASSIC, 179, 171, 0);
        self.layout_delivery(base + 1, CLASSIC, true, CLASSIC);
        self.set(FILL, 0, 10, 0);
        self.set(FILL, 199, 189, 3);
        self.binary[250] ^= 128;
        self.binary[189 * 25 + 24] ^= 1;
        self.layout_delivery(base + 2, FILL, true, FILL);
        self.binary[250] ^= 64;
        self.binary[189 * 25 + 24] ^= 2;
        self.layout_delivery(base + 3, CLASSIC, false, FILL);
        self.set(CLASSIC, 20, 28, 1);
        self.set(CLASSIC, 179, 171, 2);
        self.layout_delivery(base + 4, CLASSIC, true, CLASSIC);
        self.layout_delivery(base + 5, FILL, false, CLASSIC);
        self.force = true;
        self.async_layout(base);
        self.force = false;
    }
    fn async_layout(&mut self, base: usize) {
        let full = View {
            x: 0,
            y: 0,
            width: 200,
            height: 200,
        };
        self.set(CLASSIC, 40, 40, 2);
        self.layout_delivery(base + 6, View::default(), true, CLASSIC);
        self.set(FILL, 100, 100, 1);
        self.layout_delivery(base + 7, FILL, true, FILL);
        self.set(FILL, 99, 98, 0);
        self.view(FILL);
        self.deliver(base + 8, true, Some(DIAGONAL));
        self.check_view(true, FILL);
        self.set(full, 0, 0, 3);
        self.set(full, 199, 199, 1);
        self.set(full, 100, 99, 2);
        self.binary[0] ^= 128;
        self.binary[4999] ^= 1;
        self.layout_delivery(base + 9, full, true, full);
        self.layout_delivery(base + 10, CLASSIC, false, full);
        self.layout_delivery(base + 11, full, true, full);
        let body = View {
            height: 176,
            ..full
        };
        let rotated = View { y: 24, ..body };
        self.set(body, 0, 0, 1);
        self.set(body, 199, 175, 2);
        self.layout_delivery(base + 12, body, true, body);
        self.binary[176 * 25] ^= 128;
        self.layout_delivery(base + 13, body, true, body);
        self.set(rotated, 0, 24, 2);
        self.set(rotated, 199, 199, 1);
        self.layout_delivery(base + 14, rotated, true, rotated);
        self.binary[23 * 25 + 24] ^= 1;
        self.layout_delivery(base + 15, rotated, true, rotated);
        self.layout_delivery(base + 16, CLASSIC, false, rotated);
    }
}
