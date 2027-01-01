use super::*;
const DITHERED: u32 = 0;
const GRAYSCALE: u32 = 1;

fn test_menu(title: &CStr, selected: &mut u32) -> i32 {
    choose(title, c"TEST", ITEMS, selected, Some(&mut 0))
}
pub(super) fn run() {
    start(0);
    let mut selected = 0;
    assert_eq!(test_menu(c"HOME", &mut selected), 3);
    // SAFETY: The synchronous menu has returned before panel counters are sampled.
    unsafe {
        assert!(FULLS == 1 && UPDATES == 3 && DESTROYS == 0 && !screen_failed());
        assert!(PRIMES == 1 && CREATES == 1);
        INPUT_STEP = 0;
        SCENARIO = 1;
        assert_eq!(test_menu(c"HOME", &mut selected), -1);
        INPUT_STEP = 0;
        SCENARIO = 2;
        selected = 0;
        assert_eq!(test_menu(c"GAMES", &mut selected), 6);
        assert!(FULLS == 1 && DESTROYS == 0 && CREATES == 1);
        INPUT_STEP = 0;
        SCENARIO = 4;
        selected = 0;
        let previous = UPDATES;
        let offs = OFFS;
        assert_eq!(test_menu(c"SETTINGS", &mut selected), 6);
        assert!(UPDATES == previous + 2 + TAIL && OFFS == offs + 1 && PENDING == 0);
        SCENARIO = 0;
        while screen_updates() < 2402 - 4 {
            assert!(screen_present(true));
        }
        let fulls = FULLS;
        assert!(
            screen_present(true) && FULLS == fulls + 1 && DESTROYS == 1 && screen_updates() == 1
        );
        assert!(screen_close() && DESTROYS == 2);
    }
}
pub(super) fn failure() {
    start(3);
    assert!(test_menu(c"HOME", &mut 0) == -2 && unsafe { screen_failed() });
}
pub(super) fn titles() {
    start(1);
    set_mode(DITHERED, 2, 2);
    let mut selected = 0;
    for title in [c"HOME", c"GRAYSCALE HISTORY / DRIVE"] {
        // SAFETY: Reset the cursor between menu invocations on the same thread.
        unsafe {
            INPUT_STEP = 0;
        }
        assert_eq!(test_menu(title, &mut selected), -1);
        // SAFETY: Copy the captured title after drawing, with no concurrent renderer.
        let copy = unsafe { LAST_TITLE };
        assert_eq!(CStr::from_bytes_until_nul(&copy).unwrap(), title);
    }
}
pub(super) fn mode_change() {
    start(0);
    set_mode(DITHERED, 2, 2);
    // SAFETY: This scenario owns the active screen through the synchronous presentation.
    unsafe {
        assert!(screen_present(true));
        let fulls = FULLS;
        let previous = UPDATES;
        set_mode(GRAYSCALE, 2, 2);
        assert!(screen_present(true) && FULLS == fulls + 1 && UPDATES == previous && PENDING == 0);
        set_mode(GRAYSCALE, 5, 2);
        assert!(screen_present(true) && FULLS == fulls + 1);
        for (white, extra) in [(2, 2), (6, 3)] {
            set_mode(DITHERED, 5, white);
            assert!(screen_present(true) && FULLS == fulls + extra);
            assert!(screen_present(true) && FULLS == fulls + extra);
        }
        DISPLAY_ERROR = true;
        set_mode(GRAYSCALE, 5, 6);
        let updates = UPDATES;
        let destroys = DESTROYS;
        assert!(
            !screen_present(true)
                && screen_failed()
                && DESTROYS == destroys + 1
                && UPDATES == updates
        );
    }
}
pub(super) fn hardware() {
    start(5);
    let mut selected = 0;
    let rows = [c"FIRST", c"\x1bBACK", c"SECOND", c"\x1bCANCEL"];
    assert_eq!(choose(c"MENU", c"", rows, &mut selected, None), 2);
    assert!(selected == 2 && unsafe { DRAW_COUNT == 2 });
    start(6);
    let mut direction = 1;
    assert_eq!(
        choose(c"TUNING", c"", [c"DOSE: 7"], &mut 0, Some(&mut direction)),
        0
    );
    assert!(direction == -1 && unsafe { VALUE_DRAWS == 2 });
    assert!(unsafe { screen_close() });
}
pub(super) fn confirmations() {
    start(7);
    // SAFETY: all three labels are static C strings. This isolated fixture
    // is the only writer of the synchronous renderer's draw counter.
    unsafe {
        let before = VALUE_DRAWS;
        assert!(!menu_confirm(
            c"CONFIRM".as_ptr(),
            c"HIDDEN ACTION".as_ptr(),
            c"\x1bOVERWRITE".as_ptr(),
        ));
        assert_eq!({ VALUE_DRAWS }, before);
    }
    for (case, expected) in [(7, false), (8, false), (9, true)] {
        start(case);
        assert_eq!(
            unsafe {
                menu_confirm(
                    c"CONFIRM".as_ptr(),
                    c"CONFIRM TEST".as_ptr(),
                    c"OVERWRITE".as_ptr(),
                )
            },
            expected
        );
    }
    assert!(unsafe { screen_close() });
}
