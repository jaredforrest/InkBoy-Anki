#include "anki_review_controls.h"
#include "input.h"
#include "gb_emulator.h"

#define CLICK_GAP_US 850000

static void clear_rating(anki_review_controls_t *state)
{
    state->clicks = 0;
    state->rating = ANKI_RATING_NONE;
}

unsigned anki_review_controls_step(anki_review_controls_t *s, unsigned hardware,
                                   uint8_t pressed, int64_t now, bool board_idle)
{
    if (hardware == INPUT_BACK || (pressed & GB_BTN_B)) return ANKI_ACTION_EXIT;
    bool last = s->page + 1 >= s->pages;
    unsigned action = 0;

    if (hardware == INPUT_SELECT || (pressed & (GB_BTN_A | GB_BTN_START))) {
        if (!s->answer) {
            s->answer = true;
            s->page = 0;
            clear_rating(s);
            return ANKI_ACTION_DRAW;
        }
        if (hardware == INPUT_SELECT) {
            /* A BOOT tap always cancels an unfinished click sequence. */
            if (s->clicks) { clear_rating(s); action = ANKI_ACTION_FOOTER; }
            return action | ANKI_ACTION_REPLAY;
        }
        if (last && s->rating < ANKI_RATING_NONE) return ANKI_ACTION_SUBMIT;
        return ANKI_ACTION_REPLAY;
    }

    if (hardware == INPUT_PREVIOUS || (pressed & (GB_BTN_UP | GB_BTN_LEFT))) {
        if (last && s->answer && hardware != INPUT_PREVIOUS) {
            s->clicks = 0;
            s->rating = s->rating == ANKI_RATING_NONE ? 2 : (s->rating + 3) % 4;
            return ANKI_ACTION_FOOTER;
        }
        if (s->page) {
            s->page--;
            clear_rating(s);
            return ANKI_ACTION_DRAW;
        }
        if (s->clicks) { clear_rating(s); return ANKI_ACTION_FOOTER; }
    } else if (hardware == INPUT_NEXT || (pressed & (GB_BTN_DOWN | GB_BTN_RIGHT))) {
        if (!last) {
            s->page++;
            clear_rating(s);
            return ANKI_ACTION_DRAW;
        }
        if (s->answer && hardware == INPUT_NEXT) {
            static const unsigned ratings[] = {3, 2, 1, 0};
            if (s->clicks < 4) s->clicks++;
            s->rating = ratings[s->clicks - 1];
            s->deadline = now + (s->clicks == 4 ? 0 : CLICK_GAP_US);
            action = ANKI_ACTION_FOOTER;
        } else if (s->answer) {
            s->clicks = 0;
            s->rating = s->rating == ANKI_RATING_NONE ? 2 : (s->rating + 1) % 4;
            return ANKI_ACTION_FOOTER;
        }
    }
    if (s->clicks && now >= s->deadline && board_idle) action |= ANKI_ACTION_SUBMIT;
    return action;
}
