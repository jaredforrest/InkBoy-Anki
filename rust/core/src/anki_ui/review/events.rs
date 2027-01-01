use super::{
    Action, Audio, Card, Playback, ReviewControls, esp_timer_get_time, input_board_idle,
    input_buttons, input_hardware_event, input_wait, screen_draw_anki_footer, screen_failed,
    screen_panel, screen_present, screen_service,
};
impl Playback {
    fn present_footer(&self, controls: &ReviewControls) -> bool {
        // SAFETY: show drew this 5000-byte panel. No render borrow survives,
        // and the foreground reviewer owns the initialized footer rows.
        unsafe {
            screen_draw_anki_footer(
                screen_panel().cast(),
                controls.answer,
                controls.rating,
                controls.page,
                controls.pages,
                self.replay,
            );
        }
        // SAFETY: the footer writer returned and the reviewer has released the panel for presentation.
        unsafe { screen_present(true) }
    }

    pub(super) fn wait_action(
        &self,
        card: &Card,
        controls: &mut ReviewControls,
        audio: &mut Audio,
        held: &mut u8,
        stop: &mut bool,
    ) -> bool {
        let (mut changed, mut submit) = (false, false);
        while !changed && !submit && !*stop && !screen_failed() {
            // SAFETY: only the foreground reviewer consumes the hardware event queue while the deck is open.
            let hardware = unsafe { input_hardware_event() };
            // SAFETY: any transport change from the event completed before sampling mapped buttons.
            let raw = unsafe { input_buttons() };
            let pressed = raw & !*held;
            *held = raw;
            // SAFETY: the idle query takes a snapshot of input state without consuming another event.
            let action = controls.step(hardware, pressed, esp_timer_get_time(), unsafe {
                input_board_idle()
            });
            if action.contains(Action::EXIT) {
                *stop = true;
                break;
            }
            if action.contains(Action::DRAW) {
                audio.stop();
                changed = true;
            }
            if action.contains(Action::FOOTER) {
                audio.stop();
                if !self.present_footer(controls) {
                    *stop = true;
                    break;
                }
            }
            if action.contains(Action::REPLAY) {
                self.play(audio, card);
            }
            submit = action.contains(Action::SUBMIT);
            // SAFETY: the reviewer services the pending update without holding a display buffer.
            let busy = unsafe { screen_service() };
            if busy < 0 {
                *stop = true;
                break;
            }
            audio.poll();
            if !changed && !submit && busy == 0 {
                // SAFETY: the screen is idle and the foreground task may block until the audio or polling deadline.
                unsafe {
                    input_wait(audio.deadline(esp_timer_get_time() + 30000));
                }
            }
        }
        submit
    }
}
