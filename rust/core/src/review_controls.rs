//! Review input state machine, independent of GPIO and controller drivers.
use core::ffi::c_uint;

const NONE: u32 = 4;
/// A single input sample may request several UI effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Action(u32);

impl Action {
    pub const DRAW: Self = Self(1);
    pub const FOOTER: Self = Self(2);
    pub const REPLAY: Self = Self(4);
    pub const SUBMIT: Self = Self(8);
    pub const EXIT: Self = Self(16);
    pub const fn contains(self, action: Self) -> bool {
        self.0 & action.0 != 0
    }
    pub const fn bits(self) -> u32 {
        self.0
    }
}

impl core::ops::BitOr for Action {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}
impl core::ops::BitOrAssign for Action {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rating {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}
impl Rating {
    pub fn from_index(index: u32) -> Option<Self> {
        match index {
            0 => Some(Self::Again),
            1 => Some(Self::Hard),
            2 => Some(Self::Good),
            3 => Some(Self::Easy),
            _ => None,
        }
    }
}
const CLICK_GAP_US: i64 = 850_000;

const INPUT_NEXT: u32 = 1;
const INPUT_SELECT: u32 = 2;
const INPUT_PREVIOUS: u32 = 3;
const INPUT_BACK: u32 = 4;
const BUTTON_A: u8 = 1;
const BUTTON_B: u8 = 2;
const BUTTON_START: u8 = 8;
const BUTTON_RIGHT: u8 = 16;
const BUTTON_LEFT: u8 = 32;
const BUTTON_UP: u8 = 64;
const BUTTON_DOWN: u8 = 128;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReviewControls {
    pub answer: bool,
    pub page: u32,
    pub pages: u32,
    pub rating: u32,
    pub clicks: u32,
    pub deadline: i64,
}
crate::target_abi::layout!(ReviewControls, ANKI_REVIEW_CONTROLS_T_SIZE, ANKI_REVIEW_CONTROLS_T_ALIGN,
    answer => ANKI_REVIEW_CONTROLS_T_answer,
    page => ANKI_REVIEW_CONTROLS_T_page,
    pages => ANKI_REVIEW_CONTROLS_T_pages,
    rating => ANKI_REVIEW_CONTROLS_T_rating,
    clicks => ANKI_REVIEW_CONTROLS_T_clicks,
    deadline => ANKI_REVIEW_CONTROLS_T_deadline,
);

impl Default for ReviewControls {
    fn default() -> Self {
        Self {
            answer: false,
            page: 0,
            pages: 1,
            rating: NONE,
            clicks: 0,
            deadline: 0,
        }
    }
}

impl ReviewControls {
    fn clear_rating(&mut self) {
        self.clicks = 0;
        self.rating = NONE;
    }

    pub fn step(&mut self, hardware: u32, pressed: u8, now: i64, board_idle: bool) -> Action {
        if hardware == INPUT_BACK || pressed & BUTTON_B != 0 {
            return Action::EXIT;
        }
        let last = self.page.saturating_add(1) >= self.pages;
        let mut action = Action::default();
        if hardware == INPUT_SELECT || pressed & (BUTTON_A | BUTTON_START) != 0 {
            if !self.answer {
                self.answer = true;
                self.page = 0;
                self.clear_rating();
                return Action::DRAW;
            }
            if hardware == INPUT_SELECT {
                if self.clicks != 0 {
                    self.clear_rating();
                    action = Action::FOOTER;
                }
                return action | Action::REPLAY;
            }
            if last && self.rating < NONE {
                return Action::SUBMIT;
            }
            return Action::REPLAY;
        }

        if hardware == INPUT_PREVIOUS || pressed & (BUTTON_UP | BUTTON_LEFT) != 0 {
            if last && self.answer && hardware != INPUT_PREVIOUS {
                self.clicks = 0;
                self.rating = if self.rating == NONE {
                    2
                } else {
                    (self.rating + 3) % 4
                };
                return Action::FOOTER;
            }
            if self.page != 0 {
                self.page -= 1;
                self.clear_rating();
                return Action::DRAW;
            }
            if self.clicks != 0 {
                self.clear_rating();
                return Action::FOOTER;
            }
        } else if hardware == INPUT_NEXT || pressed & (BUTTON_DOWN | BUTTON_RIGHT) != 0 {
            if !last {
                self.page += 1;
                self.clear_rating();
                return Action::DRAW;
            }
            if self.answer && hardware == INPUT_NEXT {
                self.clicks = self.clicks.saturating_add(1).min(4);
                self.rating = 4 - self.clicks;
                self.deadline = now.saturating_add(if self.clicks == 4 { 0 } else { CLICK_GAP_US });
                action = Action::FOOTER;
            } else if self.answer {
                self.clicks = 0;
                self.rating = if self.rating == NONE {
                    2
                } else {
                    (self.rating + 1) % 4
                };
                return Action::FOOTER;
            }
        }
        if self.clicks != 0 && now >= self.deadline && board_idle {
            action |= Action::SUBMIT;
        }
        action
    }
}

/// # Safety
/// State must be a valid mutable ReviewControls object.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_review_controls_step(
    state: *mut ReviewControls,
    hardware: c_uint,
    pressed: u8,
    now: i64,
    board_idle: bool,
) -> c_uint {
    unsafe { state.as_mut() }.map_or(0, |state| {
        state.step(hardware, pressed, now, board_idle).bits()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rating_clicks_submit_only_after_deadline_and_release() {
        let mut state = ReviewControls::default();
        assert_eq!(state.step(INPUT_SELECT, 0, 1, true), Action::DRAW);
        assert!(state.step(INPUT_NEXT, 0, 10, true).contains(Action::FOOTER));
        assert_eq!(Rating::from_index(state.rating), Some(Rating::Easy));
        assert!(
            !state
                .step(0, 0, 10 + CLICK_GAP_US, false)
                .contains(Action::SUBMIT)
        );
        assert!(
            state
                .step(0, 0, 10 + CLICK_GAP_US, true)
                .contains(Action::SUBMIT)
        );
        assert_eq!(state.step(INPUT_BACK, 0, 0, true), Action::EXIT);
    }
    #[test]
    fn boot_replays_and_cancels_pending_rating() {
        let mut state = ReviewControls::default();
        state.step(INPUT_SELECT, 0, 0, true);
        state.step(INPUT_NEXT, 0, 100, true);
        let action = state.step(INPUT_SELECT, 0, 200, true);
        assert!(action.contains(Action::REPLAY));
        assert!(action.contains(Action::FOOTER));
        assert_eq!(Rating::from_index(state.rating), None);
        assert!(
            !state
                .step(0, 0, CLICK_GAP_US + 200, true)
                .contains(Action::SUBMIT)
        );
    }
}
