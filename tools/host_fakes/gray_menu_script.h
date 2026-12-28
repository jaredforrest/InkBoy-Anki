#pragma once

#include <assert.h>
#include <string.h>
#include "gray_settings_ui.h"

struct event {
    const char *title;
    unsigned count;
    int choice, direction;
};
static struct event events[32];
static unsigned event_count, event_index;

static int scripted_menu(const char *title, const char *subtitle, const char *const *items,
                         unsigned count, unsigned *selected, int *direction) {
    (void)subtitle;
    (void)items;
    (void)selected;
    assert(event_index < event_count);
    struct event e = events[event_index++];
    assert(!strcmp(title, e.title) && count == e.count);
    if (direction)
        *direction = e.direction;
    assert(e.choice < 0 || (unsigned)e.choice < count);
    return e.choice;
}

static void push(const char *title, unsigned count, int choice, int direction) {
    events[event_count++] = (struct event){title, count, choice, direction};
}

static void reset_events(void) { event_count = event_index = 0; }
static void back_main(void) { push("GRAYSCALE HISTORY / DRIVE", 11, 10, 1); }

static void main_change(unsigned row, int direction) {
    reset_events();
    push("GRAYSCALE HISTORY / DRIVE", 11, (int)row, direction);
    back_main();
    gray_adaptive_settings();
    assert(event_index == event_count);
}
