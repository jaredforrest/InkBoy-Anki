//! Exercise the board-facing ABI with the event values from input.h.
use anyhow::{Result, ensure};
use inkboy_core::review_controls::{Action, ReviewControls, anki_review_controls_step};

const NEXT: u32 = 1;
const SELECT: u32 = 2;
const BACK: u32 = 4;
const A: u8 = 1;
const RIGHT: u8 = 16;
const UNRATED: u32 = 4;

fn step(state: &mut ReviewControls, key: u32, buttons: u8, time: i64, idle: bool) -> u32 {
    // SAFETY: the exported function has exclusive access for this call.
    unsafe { anki_review_controls_step(state, key, buttons, time, idle) }
}

fn rating(clicks: u32) -> Result<()> {
    let mut state = ReviewControls {
        answer: true,
        ..Default::default()
    };
    for index in 0..clicks {
        ensure!(
            step(&mut state, NEXT, 0, i64::from(index) * 100_000, false) == Action::FOOTER.bits()
        );
    }
    ensure!(state.rating == 4 - clicks);
    let deadline = state.deadline;
    let mut released = state;
    ensure!(step(&mut state, 0, 0, deadline, false) == 0);
    ensure!(
        step(&mut state, SELECT, 0, deadline, true) == (Action::FOOTER | Action::REPLAY).bits()
    );
    ensure!(state.rating == UNRATED);
    ensure!(step(&mut state, 0, 0, 2_000_000, true) == 0);
    ensure!(step(&mut released, 0, 0, deadline, true) == Action::SUBMIT.bits());
    ensure!(released.rating == 4 - clicks);
    Ok(())
}

pub(super) fn run() -> Result<()> {
    let mut state = ReviewControls::default();
    ensure!(step(&mut state, SELECT, 0, 0, true) == Action::DRAW.bits());
    ensure!(state.answer && state.rating == UNRATED);
    state.pages = 2;
    ensure!(step(&mut state, SELECT, 0, 1, true) == Action::REPLAY.bits());
    ensure!(step(&mut state, NEXT, 0, 2, true) == Action::DRAW.bits());
    ensure!(state.page == 1 && state.clicks == 0 && state.rating == UNRATED);
    ensure!(step(&mut state, SELECT, 0, 3, true) == Action::REPLAY.bits());
    ensure!(step(&mut state, 0, A, 4, true) == Action::REPLAY.bits());
    for clicks in 1..=4 {
        rating(clicks)?;
    }
    controller()
}

fn controller() -> Result<()> {
    let mut state = ReviewControls {
        answer: true,
        ..Default::default()
    };
    ensure!(step(&mut state, 0, RIGHT, 0, true) == Action::FOOTER.bits());
    ensure!(state.rating == 2);
    ensure!(step(&mut state, SELECT, 0, 1, true) == Action::REPLAY.bits());
    ensure!(step(&mut state, 0, A, 2, true) == Action::SUBMIT.bits());
    ensure!(step(&mut state, BACK, 0, 3, true) == Action::EXIT.bits());
    Ok(())
}
