#pragma once

static void navigation(void) {
    start(0);
    unsigned selected = 0;
    int direction = 0;
    assert(menu_choose("HOME", "TEST", items, 7, &selected, &direction) ==
           3); /* NEXT/SELECT hardware navigation. */
    assert(fulls == 1 && customs == 3 && destroys == 0 && !screen_failed());
    assert(primes == 1 && creates == 1);
    input_step = 0;
    scenario = 1;
    assert(menu_choose("HOME", "TEST", items, 7, &selected, &direction) ==
           -1); /* Controller B returns. */
    input_step = 0;
    scenario = 2;
    selected = 0;
    assert(menu_choose("GAMES", "TEST", items, 7, &selected, &direction) ==
           6);                                           /* Up wraps across pages. */
    assert(fulls == 1 && destroys == 0 && creates == 1); /* Context reused across menus. */
    input_step = 0;
    scenario = 4;
    selected = 0;
    unsigned previous_customs = customs, previous_offs = offs;
    assert(menu_choose("SETTINGS", "TEST", items, 7, &selected, &direction) == 6);
    assert(customs == previous_customs + 2 + tail && offs == previous_offs + 1 &&
           !pending); /* One held UP, settling tail, idle power off. */
    scenario = 0;
    while (screen_updates() < SSD1681_MAX_UPDATES - 4)
        assert(screen_present(true));
    unsigned previous_fulls = fulls;
    assert(screen_present(true) && fulls == previous_fulls + 1 && destroys == 1 &&
           screen_updates() == 1); /* Lifetime cap reinitializes. */
    assert(screen_close() && destroys == 2);
}

static void display_failure(void) {
    start(3);
    unsigned selected = 0;
    int direction = 0;
    assert(menu_choose("HOME", "TEST", items, 7, &selected, &direction) == -2 && screen_failed());
}

static void long_titles(void) {
    start(1);
    set_mode(DISPLAY_DITHERED, 2, 2);
    unsigned selected = 0;
    int direction = 0;
    /* Titles that would not fit beside the mode name fall back to the title alone. */
    assert(menu_choose("HOME", "TEST", items, 7, &selected, &direction) == -1 &&
           !strcmp(last_title, "HOME"));
    input_step = 0;
    assert(menu_choose("GRAYSCALE HISTORY / DRIVE", "TEST", items, 7, &selected, &direction) ==
               -1 &&
           !strcmp(last_title, "GRAYSCALE HISTORY / DRIVE"));
}

static void mode_change(void) {
    /* A mode change applies to the next menu draw with a clean reference and no gameplay scan. */
    start(0);
    set_mode(DISPLAY_DITHERED, 2, 2);
    assert(screen_present(true));
    unsigned before_fulls = fulls, before_customs = customs;
    set_mode(DISPLAY_GRAYSCALE, 2, 2);
    assert(screen_present(true) && fulls == before_fulls + 1 && customs == before_customs &&
           !pending);
    set_mode(DISPLAY_GRAYSCALE, 5, 2);
    assert(screen_present(true) &&
           fulls == before_fulls + 1); /* Pulse budgets only matter when dithered. */
    set_mode(DISPLAY_DITHERED, 5, 2);
    assert(screen_present(true) && fulls == before_fulls + 2);
    assert(screen_present(true) &&
           fulls == before_fulls + 2); /* The new budget is cached: no further clean. */
    set_mode(DISPLAY_DITHERED, 5, 6);
    assert(screen_present(true) && fulls == before_fulls + 3);
    assert(screen_present(true) && fulls == before_fulls + 3);
    display_error = true;
    set_mode(DISPLAY_GRAYSCALE, 5, 6);
    before_customs = customs;
    unsigned before_destroys = destroys;
    assert(!screen_present(true) && screen_failed() && destroys == before_destroys + 1 &&
           customs == before_customs);
}

static void hardware_navigation(void) {
    start(5);
    const char *rows[] = {"FIRST", MENU_BACK, "SECOND", MENU_CANCEL};
    unsigned selected = 0;
    assert(menu_choose("MENU", "", rows, 4, &selected, NULL) == 2 && selected == 2 &&
           draw_count == 2);
    start(6);
    const char *value[] = {"DOSE: 7"};
    int direction = 1;
    selected = 0;
    assert(menu_choose("TUNING", "", value, 1, &selected, &direction) == 0 && direction == -1 &&
           value_draws == 2);
    assert(screen_close());
}

static void confirmations(void) {
    start(7);
    assert(!menu_confirm("CONFIRM", "CONFIRM TEST", "OVERWRITE"));
    start(8);
    assert(!menu_confirm("CONFIRM", "CONFIRM TEST", "OVERWRITE"));
    start(9);
    assert(menu_confirm("CONFIRM", "CONFIRM TEST", "OVERWRITE"));
    assert(screen_close());
}
