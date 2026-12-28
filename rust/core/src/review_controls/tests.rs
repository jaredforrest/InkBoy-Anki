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
