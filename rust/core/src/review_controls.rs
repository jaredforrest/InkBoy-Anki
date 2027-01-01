//! Review input state machine, independent of GPIO and controller drivers.
use core::ffi::c_uint;

const NONE: u32 = 4;
mod actions;
pub use actions::{Action, Rating};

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

    fn select(&mut self, hardware: u32, last: bool) -> Action {
        let mut action = Action::default();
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
        Action::REPLAY
    }

    fn previous(&mut self, hardware: u32, last: bool) -> Action {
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
        Action::default()
    }

    fn next(&mut self, hardware: u32, last: bool, now: i64) -> Action {
        if !last {
            self.page += 1;
            self.clear_rating();
            return Action::DRAW;
        }
        if self.answer && hardware == INPUT_NEXT {
            self.clicks = self.clicks.saturating_add(1).min(4);
            self.rating = 4 - self.clicks;
            self.deadline = now.saturating_add(if self.clicks == 4 { 0 } else { CLICK_GAP_US });
            return Action::FOOTER;
        } else if self.answer {
            self.clicks = 0;
            self.rating = if self.rating == NONE {
                2
            } else {
                (self.rating + 1) % 4
            };
            return Action::FOOTER;
        }
        Action::default()
    }

    pub fn step(&mut self, hardware: u32, pressed: u8, now: i64, board_idle: bool) -> Action {
        if hardware == INPUT_BACK || pressed & BUTTON_B != 0 {
            return Action::EXIT;
        }
        let last = self.page.saturating_add(1) >= self.pages;
        if hardware == INPUT_SELECT || pressed & (BUTTON_A | BUTTON_START) != 0 {
            return self.select(hardware, last);
        }
        let mut action = Action::default();
        if hardware == INPUT_PREVIOUS || pressed & (BUTTON_UP | BUTTON_LEFT) != 0 {
            return self.previous(hardware, last);
        } else if hardware == INPUT_NEXT || pressed & (BUTTON_DOWN | BUTTON_RIGHT) != 0 {
            action = self.next(hardware, last, now);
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
    // SAFETY: the caller exclusively lends initialized control state or supplies null for no action.
    unsafe { state.as_mut() }.map_or(0, |state| {
        state.step(hardware, pressed, now, board_idle).bits()
    })
}

#[cfg(test)]
mod tests;
