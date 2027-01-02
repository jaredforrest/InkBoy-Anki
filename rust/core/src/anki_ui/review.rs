use super::{
    Action, Audio, CStr, Card, JOURNAL, NONE, Rating, ReviewCard, ReviewControls, ReviewSession,
    SNAPSHOT, clock_now, draw, esp_timer_get_time, inkboy_anki_current_millis,
    inkboy_anki_minutes_west, input_board_idle, input_buttons, input_clear_events,
    input_hardware_event, input_wait, input_wait_release, notice, screen_draw_review_footer,
    screen_failed, screen_panel, screen_present, screen_service, screen_use_card_shades,
};

fn reset_buttons() {
    // SAFETY: the reviewer owns the foreground queue and discards events only after release.
    unsafe {
        input_wait_release();
        input_clear_events();
    }
}
struct Playback {
    field: u32,
    source: u32,
    replay: bool,
}
impl Playback {
    fn show(&mut self, card: &Card, controls: &mut ReviewControls, audio: &mut Audio) -> bool {
        let previous = (self.field, self.source);
        if !draw(
            card,
            controls,
            &mut self.field,
            &mut self.source,
            &mut self.replay,
        ) {
            notice(
                c"CARD DISPLAY ERROR",
                c"CHECK FONT FILES",
                c"REVIEW NOT CHANGED",
            );
            return false;
        }
        if previous != (self.field, self.source) {
            audio.stop();
            self.play(audio, card);
        }
        true
    }

    fn play(&self, audio: &mut Audio, card: &Card) {
        if self.replay {
            // SAFETY: draw only enables replay when card.fields is a valid string.
            audio.play(
                unsafe { CStr::from_ptr(card.fields) },
                self.field,
                self.source,
            );
        }
    }
}
mod events;
fn review_card(
    session: &mut ReviewSession,
    review: &mut ReviewCard,
    audio: &mut Audio,
    held: &mut u8,
) -> bool {
    let mut stop = false;
    let mut graded = false;
    let mut controls = ReviewControls::default();
    let mut playing = Playback {
        field: NONE,
        source: NONE,
        replay: false,
    };
    let shown = esp_timer_get_time();
    while !graded && !stop && !screen_failed() {
        if !playing.show(&review.card, &mut controls, audio) {
            return false;
        }
        let submit = playing.wait_action(&review.card, &mut controls, audio, held, &mut stop);
        if submit {
            audio.stop();
            let Some(rating) = Rating::from_index(controls.rating) else {
                continue;
            };
            let duration = ((esp_timer_get_time() - shown) / 1000) as u32;
            if !session.grade(
                review,
                // SAFETY: the platform reads its initialized wall clock and returns a scalar timestamp.
                unsafe { inkboy_anki_current_millis() },
                rating,
                duration,
            ) {
                notice(c"REVIEW UNSAVED", c"CHECK CARD OR SD", c"TRY AGAIN");
                stop = true;
            } else {
                graded = true;
            }
        }
    }
    !stop
}

pub(super) fn review_deck(deck: &CStr) {
    let mut now = 0;
    // SAFETY: the valid-clock path writes one i64 into the independent local slot.
    if !unsafe { clock_now(&mut now) } {
        notice(
            c"CLOCK REQUIRED",
            c"SYNC ON WIFI FIRST",
            c"THEN REVIEW OFFLINE",
        );
        return;
    }
    // SAFETY: clock_now supplied epoch seconds. The platform computes the zone offset in local storage.
    let Ok(mut session) = ReviewSession::open(SNAPSHOT, JOURNAL, now, unsafe {
        inkboy_anki_minutes_west(now)
    }) else {
        notice(c"COLLECTION ERROR", c"SYNC ON WIFI FIRST", c"CHECK SD CARD");
        return;
    };
    // SAFETY: the menu has returned, leaving the reviewer as the foreground controller consumer.
    let mut held = unsafe { input_buttons() };
    reset_buttons();
    let mut stop = false;
    let mut audio = Audio::new();
    while !stop && !screen_failed() {
        let mut review = match session.next(deck) {
            Ok(review) => review,
            Err(status) => {
                notice(
                    if status == 12 {
                        c"ALL DONE"
                    } else {
                        c"REVIEW ERROR"
                    },
                    if status == 12 {
                        c"NO MORE DUE CARDS"
                    } else {
                        c"CHECK COLLECTION"
                    },
                    c"BACK TO ANKI",
                );
                break;
            }
        };
        stop = !review_card(&mut session, &mut review, &mut audio, &mut held);
    }
    audio.stop();
    // SAFETY: the last draw released its frame. Disable the optional shade source before returning to the menu.
    unsafe { screen_use_card_shades(false, false) };
    reset_buttons();
}
