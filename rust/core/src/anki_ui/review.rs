use super::*;

fn reset_buttons() {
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
use events::wait_action;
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
    let shown = unsafe { esp_timer_get_time() };
    while !graded && !stop && !unsafe { screen_failed() } {
        if !playing.show(&review.card, &mut controls, audio) {
            return false;
        }
        let submit = wait_action(
            &review.card,
            &mut controls,
            &playing,
            audio,
            held,
            &mut stop,
        );
        if submit {
            audio.stop();
            let Some(rating) = Rating::from_index(controls.rating) else {
                continue;
            };
            let duration = ((unsafe { esp_timer_get_time() } - shown) / 1000) as u32;
            if !session.grade(
                review,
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

pub(super) fn review_deck(deck: *const c_char) {
    let mut now = 0;
    if !unsafe { clock_now(&mut now) } {
        notice(
            c"CLOCK REQUIRED",
            c"SYNC ON WIFI FIRST",
            c"THEN REVIEW OFFLINE",
        );
        return;
    }
    let Ok(mut session) = ReviewSession::open(SNAPSHOT, JOURNAL, now, unsafe {
        inkboy_anki_minutes_west(now)
    }) else {
        notice(c"COLLECTION ERROR", c"SYNC ON WIFI FIRST", c"CHECK SD CARD");
        return;
    };
    // SAFETY: The menu supplies either a static empty string or an owned deck name.
    let deck = unsafe { CStr::from_ptr(deck) };
    let mut held = unsafe { input_buttons() };
    reset_buttons();
    let mut stop = false;
    let mut audio = Audio::new();
    while !stop && !unsafe { screen_failed() } {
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
    unsafe { screen_use_card_shades(false, false) };
    reset_buttons();
}
