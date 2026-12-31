use super::{
    Action, Audio, Card, Playback, ReviewControls, esp_timer_get_time, input_board_idle,
    input_buttons, input_hardware_event, input_wait, screen_draw_anki_footer, screen_failed,
    screen_panel, screen_present, screen_service,
};
impl Playback {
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
            let hardware = unsafe { input_hardware_event() };
            let raw = unsafe { input_buttons() };
            let pressed = raw & !*held;
            *held = raw;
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
                unsafe {
                    audio.stop();
                    screen_draw_anki_footer(
                        screen_panel().cast(),
                        controls.answer,
                        controls.rating,
                        controls.page,
                        controls.pages,
                        self.replay,
                    );
                }
                if !unsafe { screen_present(true) } {
                    *stop = true;
                    break;
                }
            }
            if action.contains(Action::REPLAY) {
                self.play(audio, card);
            }
            submit = action.contains(Action::SUBMIT);
            let busy = unsafe { screen_service() };
            if busy < 0 {
                *stop = true;
                break;
            }
            audio.poll();
            if !changed && !submit && busy == 0 {
                unsafe {
                    input_wait(audio.deadline(esp_timer_get_time() + 30000));
                }
            }
        }
        submit
    }
}
