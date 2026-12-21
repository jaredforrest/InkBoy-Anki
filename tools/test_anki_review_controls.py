from host_build import run

run(r'''
#include <assert.h>
#include "anki_review_controls.h"
#include "input.h"
#include "gb_emulator.h"

int main(void) {
    anki_review_controls_t s = ANKI_REVIEW_CONTROLS_DEFAULT;
    assert(anki_review_controls_step(&s, INPUT_SELECT, 0, 0, true) == ANKI_ACTION_DRAW);
    assert(s.answer && s.rating == ANKI_RATING_NONE);
    s.pages = 2;
    assert(anki_review_controls_step(&s, INPUT_SELECT, 0, 1, true) == ANKI_ACTION_REPLAY);
    assert(anki_review_controls_step(&s, INPUT_NEXT, 0, 2, true) == ANKI_ACTION_DRAW);
    assert(s.page == 1 && s.clicks == 0 && s.rating == ANKI_RATING_NONE);
    assert(anki_review_controls_step(&s, INPUT_SELECT, 0, 3, true) == ANKI_ACTION_REPLAY);
    assert(anki_review_controls_step(&s, INPUT_NONE, GB_BTN_A, 4, true) == ANKI_ACTION_REPLAY);

    /* Each click count maps to the expected rating; BOOT never commits it. */
    for (unsigned n = 1; n <= 4; ++n) {
        s = (anki_review_controls_t)ANKI_REVIEW_CONTROLS_DEFAULT;
        s.answer = true;
        for (unsigned i = 0; i < n; ++i)
            assert(anki_review_controls_step(&s, INPUT_NEXT, 0, i * 100000, false) == ANKI_ACTION_FOOTER);
        assert(s.rating == 4 - n);
        assert(anki_review_controls_step(&s, INPUT_NONE, 0, s.deadline, false) == 0);
        assert(anki_review_controls_step(&s, INPUT_SELECT, 0, s.deadline, true) ==
               (ANKI_ACTION_FOOTER | ANKI_ACTION_REPLAY));
        assert(s.rating == ANKI_RATING_NONE);
        assert(anki_review_controls_step(&s, INPUT_NONE, 0, 2000000, true) == 0);
    }
    for (unsigned n = 1; n <= 4; ++n) {
        s = (anki_review_controls_t)ANKI_REVIEW_CONTROLS_DEFAULT;
        s.answer = true;
        for (unsigned i = 0; i < n; ++i)
            anki_review_controls_step(&s, INPUT_NEXT, 0, i * 100000, false);
        assert(anki_review_controls_step(&s, INPUT_NONE, 0, s.deadline, true) == ANKI_ACTION_SUBMIT);
        assert(s.rating == 4 - n);
    }
    s = (anki_review_controls_t)ANKI_REVIEW_CONTROLS_DEFAULT;
    s.answer = true;
    assert(anki_review_controls_step(&s, INPUT_NONE, GB_BTN_RIGHT, 0, true) == ANKI_ACTION_FOOTER);
    assert(s.rating == 2);
    assert(anki_review_controls_step(&s, INPUT_SELECT, 0, 1, true) == ANKI_ACTION_REPLAY);
    assert(anki_review_controls_step(&s, INPUT_NONE, GB_BTN_A, 2, true) == ANKI_ACTION_SUBMIT);
    assert(anki_review_controls_step(&s, INPUT_BACK, 0, 3, true) == ANKI_ACTION_EXIT);
    return 0;
}
''', modules=['anki_review_controls.c'])
