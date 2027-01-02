use super::{
    CStr, Card, DeckConfig, FONTS, JOURNAL, SNAPSHOT, Session, anki_card_clear, anki_study_close,
    anki_study_next, anki_study_open, anki_submit_grade, elapsed, esp_log_write,
    inkboy_anki_current_millis, memory, ptr, screen_panel, screen_present, start, time, vTaskDelay,
};
use crate::{
    card_layout::{RenderOutputs, RenderRequest, render_card_shaded},
    screen_draw::screen_draw_review_footer,
};
use core::mem::MaybeUninit;

#[derive(Clone, Copy)]
struct CardPage {
    answer: bool,
    index: u32,
}

fn paint(
    card: &Card,
    CardPage { answer, index }: CardPage,
    pages: &mut u32,
    live: bool,
    panel: *mut [u8; 5000],
) -> bool {
    // SAFETY: The loaded card owns its text. The renderer receives separate counters and a full writable panel.
    unsafe {
        render_card_shaded(
            RenderRequest {
                directory: FONTS.as_ptr(),
                fields: card.fields,
                explicit: if live {
                    card.layout.as_ptr()
                } else {
                    ptr::null()
                },
                answer,
                page: index,
            },
            RenderOutputs {
                pages,
                audio: ptr::null_mut(),
                audio_source: ptr::null_mut(),
            },
            panel,
            None,
        )
    }
}
fn page(card: &Card, deck: u32, position: CardPage, pages: &mut u32, live: bool) -> bool {
    let CardPage { answer, index } = position;
    // SAFETY: The probe owns the screen workspace and uses the fixed 5000-byte frame layout.
    let panel = unsafe { screen_panel() }.cast();
    let t = start();
    let mut ok = paint(card, position, pages, live, panel);
    let ready = start();
    if ok {
        // SAFETY: The panel remains exclusively owned through the footer draw and presentation.
        unsafe {
            let controls = crate::review_controls::ReviewControls {
                answer,
                rating: 2,
                page: index,
                pages: *pages,
                ..Default::default()
            };
            screen_draw_review_footer(panel, &controls, false);
            ok = screen_present(true);
        }
    }
    let render = (ready - t) / 1000;
    if live {
        log!(
            3,
            c"LIVE_RENDER side=%u success=%d render_ms=%lld display_ms=%lld\n",
            u32::from(answer),
            i32::from(ok),
            render,
            elapsed(ready)
        );
        memory(c"live_render");
    } else {
        log!(
            3,
            c"CARD_PAGE deck=%u side=%u page=%u ok=%d render_ms=%lld display_ms=%lld\n",
            deck,
            u32::from(answer),
            index,
            i32::from(ok),
            render,
            elapsed(ready)
        );
        memory(c"rendered");
    }
    ok
}

pub(super) fn render(card: &Card, deck: u32, live: bool) -> bool {
    for answer in [false, true] {
        let mut pages = 1;
        let mut index = 0;
        while index < pages {
            if !page(card, deck, CardPage { answer, index }, &mut pages, live) {
                return false;
            }
            if live {
                break;
            }
            // SAFETY: The review loop runs in task context with no display lock held during delay.
            unsafe { vTaskDelay(250) }
            index += 1;
        }
    }
    true
}

fn sample_grade(stamp: i64) -> crate::review_record::Grade {
    crate::review_record::Grade {
        review_id: stamp,
        rating: 3,
        duration: 1200,
    }
}

pub(super) fn review(name: &CStr, index: u32) -> bool {
    let mut study = MaybeUninit::<Session>::uninit();
    // SAFETY: The C card record contains integers, raw pointers and byte arrays with valid zero defaults.
    let mut card: Card = unsafe { core::mem::zeroed() };
    let mut deck = MaybeUninit::<DeckConfig>::uninit();
    let t = start();
    // SAFETY: Open initializes session storage on success. Card fields are consumed before clearing and close.
    unsafe {
        let status = anki_study_open(
            study.as_mut_ptr(),
            SNAPSHOT.as_ptr(),
            JOURNAL.as_ptr(),
            time(ptr::null_mut()),
            0,
        );
        if status != 0 {
            log!(1, c"STUDY_OPEN_FAILED %d\n", status);
            return false;
        }
        let status = anki_study_next(
            study.as_mut_ptr(),
            name.as_ptr(),
            &mut card,
            deck.as_mut_ptr(),
        );
        log!(
            3,
            c"NEXT_CARD %s %d MS %lld\n",
            name.as_ptr(),
            status,
            elapsed(t)
        );
        if status != 0 {
            anki_study_close(study.as_mut_ptr());
            return false;
        }
        memory(c"card_loaded");
        let rendered = render(&card, index, false);
        let stamp = inkboy_anki_current_millis();
        let t = start();
        let ok = rendered
            && anki_submit_grade(
                study.as_mut_ptr(),
                JOURNAL.as_ptr(),
                &mut card,
                deck.as_ptr(),
                sample_grade(stamp),
            );
        log!(
            3,
            c"OFFLINE_GRADE %u %d MS %lld\n",
            index,
            i32::from(ok),
            elapsed(t)
        );
        anki_card_clear(&mut card);
        anki_study_close(study.as_mut_ptr());
        ok
    }
}
