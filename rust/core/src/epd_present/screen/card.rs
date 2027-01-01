//! The 24-row footer moves above the shade buffer on an inverted panel.
use super::View;

const PANEL: u8 = 200;
const FOOTER: u8 = 24;
const BODY: u8 = PANEL - FOOTER;
pub(super) const SHADE_BYTES: usize = PANEL as usize * BODY as usize / 4;

/// Transparent so existing callers can pass their C rotation flag unchanged.
#[repr(transparent)]
pub(super) struct CardOrientation {
    rotated: bool,
}

impl CardOrientation {
    pub(super) fn body(self) -> View {
        View {
            x: 0,
            y: if self.rotated { FOOTER } else { 0 },
            width: PANEL,
            height: BODY,
        }
    }
}

#[test]
fn rotation_preserves_the_packed_body_and_excludes_the_footer() {
    let upright = CardOrientation { rotated: false }.body();
    let inverted = CardOrientation { rotated: true }.body();
    assert_eq!(upright.y, 0);
    assert_eq!(inverted, View { y: 24, ..upright });
    assert_eq!(inverted.height + inverted.y, PANEL);
    assert_eq!(SHADE_BYTES, 8800);
}
