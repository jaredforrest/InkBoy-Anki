#pragma once

#include <stdbool.h>
#include <stdint.h>

enum {
    ANKI_RATING_NONE = 4,
    ANKI_ACTION_DRAW = 1,
    ANKI_ACTION_FOOTER = 2,
    ANKI_ACTION_REPLAY = 4,
    ANKI_ACTION_SUBMIT = 8,
    ANKI_ACTION_EXIT = 16
};

typedef struct {
    bool answer;
    unsigned page, pages, rating, clicks;
    int64_t deadline;
} anki_review_controls_t;

#define ANKI_REVIEW_CONTROLS_DEFAULT {.pages = 1, .rating = ANKI_RATING_NONE}

/* Update one input event. BOOT can reveal, replay or go back a page,
 * while only an explicit rating and confirmation can submit a review. */
unsigned anki_review_controls_step(anki_review_controls_t *state, unsigned hardware,
                                   uint8_t pressed, int64_t now, bool board_idle);
