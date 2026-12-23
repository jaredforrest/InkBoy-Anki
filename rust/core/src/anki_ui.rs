//! InkBoy's Anki deck picker and offline review UI.
use crate::{
    card_layout::inkboy_render_card_with_media,
    collection::{Card, anki_card_clear, anki_collection_open},
    deck_config::{DeckConfig, Statement},
    frame::orientation_rotated,
    review_controls::ReviewControls,
    study_session::{
        Session, anki_study_close, anki_study_grade, anki_study_next, anki_study_open,
    },
    template_layout::anki_template_layout,
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    mem::MaybeUninit,
    ptr,
};

const SNAPSHOT: &CStr = c"/sdcard/inkboy/collection.anki2";
const JOURNAL: &CStr = c"/sdcard/inkboy/reviews.log";
const FONTS: &CStr = c"/sdcard/inkboy/fonts";
const NONE: u32 = u32::MAX;
const MAX_DECKS: usize = 128;
use crate::local_config::LocalConfig;
#[repr(C)]
struct Audio {
    file: *mut c_void,
    next: i64,
    draining: bool,
}
unsafe extern "C" {
    fn inkboy_anki_prepare_hardware(config: *const LocalConfig);
    fn inkboy_anki_restore_hardware();
    fn inkboy_anki_sync_clock() -> bool;
    fn inkboy_anki_refresh(key: *const c_char, uploaded: *mut u32) -> bool;
    fn anki_wifi_start(ssid: *const c_char, password: *const c_char) -> bool;
    fn anki_wifi_stop();
    fn game_storage_mount() -> c_int;
    fn screen_message(
        title: *const c_char,
        line1: *const c_char,
        line2: *const c_char,
        footer: *const c_char,
    ) -> bool;
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fclose(file: *mut c_void) -> c_int;
    fn fscanf(file: *mut c_void, format: *const c_char, ...) -> c_int;
    fn fprintf(file: *mut c_void, format: *const c_char, ...) -> c_int;
    fn fflush(file: *mut c_void) -> c_int;
    fn fileno(file: *mut c_void) -> c_int;
    fn fsync(fd: c_int) -> c_int;
    fn inkboy_anki_minutes_west(seconds: i64) -> c_int;
    fn inkboy_anki_current_millis() -> i64;
    fn clock_now(now: *mut i64) -> bool;
    fn screen_panel() -> *mut u8;
    fn screen_draw_anki_footer(
        frame: *mut [u8; 5000],
        answer: bool,
        rating: u32,
        page: u32,
        pages: u32,
        replay: bool,
    );
    fn screen_present(changed: bool) -> bool;
    fn screen_failed() -> bool;
    fn screen_service() -> c_int;
    fn menu_notice(title: *const c_char, line1: *const c_char, line2: *const c_char);
    fn menu_choose(
        title: *const c_char,
        subtitle: *const c_char,
        items: *const *const c_char,
        count: u32,
        selected: *mut u32,
        direction: *mut c_int,
    ) -> c_int;
    fn anki_audio_available(fields: *const c_char, ordinal: u32, source: u32) -> bool;
    fn anki_audio_stop(audio: *mut Audio);
    fn anki_audio_play(audio: *mut Audio, fields: *const c_char, ordinal: u32, source: u32);
    fn anki_audio_poll(audio: *mut Audio);
    fn anki_audio_deadline(audio: *const Audio, fallback: i64) -> i64;
    fn input_buttons() -> u8;
    fn input_wait_release();
    fn input_clear_events();
    fn input_hardware_event() -> u32;
    fn input_board_idle() -> bool;
    fn input_wait(deadline: i64);
    fn esp_timer_get_time() -> i64;
    fn access(path: *const c_char, mode: c_int) -> c_int;
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
    fn strdup(value: *const c_char) -> *mut c_char;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_column_text(stmt: *mut c_void, column: c_int) -> *const c_char;
    fn sqlite3_column_int(stmt: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_int64(stmt: *mut c_void, column: c_int) -> i64;
}
const CONFIG: &CStr = c"/sdcard/inkboy/standalone.cfg";
const BACKUP: &CStr = c"/sdcard/inkboy/collection.previous";
const LAST_SYNC: &CStr = c"/sdcard/inkboy/last-sync";

fn last_sync() -> i64 {
    let file = unsafe { fopen(LAST_SYNC.as_ptr(), c"r".as_ptr()) };
    if file.is_null() {
        return 0;
    }
    let mut value = 0i64;
    if unsafe { fscanf(file, c"%lld".as_ptr(), &mut value) } != 1 {
        value = 0;
    }
    unsafe {
        fclose(file);
    }
    value
}
fn mark_sync() {
    let file = unsafe { fopen(LAST_SYNC.as_ptr(), c"w".as_ptr()) };
    if file.is_null() {
        return;
    }
    let now = unsafe { inkboy_anki_current_millis() } / 1000;
    if unsafe { fprintf(file, c"%lld\n".as_ptr(), now) } > 0 && unsafe { fflush(file) } == 0 {
        unsafe {
            fsync(fileno(file));
        }
    }
    unsafe {
        fclose(file);
    }
}
fn message(first: &CStr, second: &CStr) -> bool {
    unsafe {
        screen_message(
            c"ANKI".as_ptr(),
            first.as_ptr(),
            second.as_ptr(),
            c"".as_ptr(),
        )
    }
}
fn inkboy_anki_sync_now(config: &LocalConfig, manual: bool) -> bool {
    if !message(c"CONNECTING WIFI", c"DIRECT ANKIWEB SYNC") {
        return false;
    }
    if !unsafe { anki_wifi_start(config.ssid.as_ptr(), config.password.as_ptr()) } {
        if manual {
            notice(c"OFFLINE", c"LOCAL REVIEWS SAFE", c"SYNC LATER");
        }
        return false;
    }
    if !unsafe { inkboy_anki_sync_clock() } {
        unsafe {
            anki_wifi_stop();
        }
        if manual {
            notice(
                c"TIME SYNC FAILED",
                c"LOCAL REVIEWS SAFE",
                c"TRY AGAIN LATER",
            );
        }
        return false;
    }
    if !message(c"SYNCING COLLECTION", c"PLEASE WAIT") {
        unsafe {
            anki_wifi_stop();
        }
        return false;
    }
    let mut uploaded = 0;
    let ok = unsafe { inkboy_anki_refresh(config.key.as_ptr(), &mut uploaded) };
    unsafe {
        anki_wifi_stop();
    }
    if ok {
        mark_sync();
    }
    if manual {
        if ok {
            notice(c"SYNC COMPLETE", c"COLLECTION UPDATED", c"READY TO REVIEW");
        } else {
            notice(c"SYNC FAILED", c"LOCAL REVIEWS SAFE", c"TRY AGAIN LATER");
        }
    }
    ok
}
unsafe fn inkboy_anki_setup(config: *mut LocalConfig) -> bool {
    if unsafe { game_storage_mount() } != 0 {
        notice(c"ANKI SD ERROR", c"CHECK SD CARD", c"THEN TRY AGAIN");
        return false;
    }
    if unsafe { access(CONFIG.as_ptr(), 0) } != 0 {
        notice(
            c"ANKI SETUP REQUIRED",
            c"PREPARE STANDALONE.CFG",
            c"ON THE SD CARD",
        );
        return false;
    }
    if !unsafe { crate::local_config::inkboy_anki_read_config(CONFIG.as_ptr(), config) } {
        notice(
            c"ANKI CONFIG ERROR",
            c"CHECK STANDALONE.CFG",
            c"ON THE SD CARD",
        );
        return false;
    }
    let config = unsafe { &*config };
    unsafe {
        inkboy_anki_prepare_hardware(config);
    }
    unsafe {
        crate::sync_client::anki_sync_recover_snapshot(SNAPSHOT.as_ptr(), BACKUP.as_ptr());
    }
    let now = unsafe { inkboy_anki_current_millis() } / 1000;
    let last = last_sync();
    if unsafe { access(SNAPSHOT.as_ptr(), 0) } != 0
        || last <= 0
        || now < last
        || now - last >= 86400
    {
        inkboy_anki_sync_now(config, false);
    }
    true
}
fn inkboy_anki_finish(config: &mut LocalConfig) {
    if !unsafe { screen_failed() } && unsafe { access(JOURNAL.as_ptr(), 0) } == 0 {
        inkboy_anki_sync_now(config, false);
    }
    // Explicitly clear the credentials before returning to the player.
    unsafe {
        ptr::write_bytes(config, 0, 1);
        inkboy_anki_restore_hardware();
    }
}

fn notice(title: &CStr, first: &CStr, second: &CStr) {
    unsafe {
        menu_notice(title.as_ptr(), first.as_ptr(), second.as_ptr());
    }
}
fn reset_buttons() {
    unsafe {
        input_wait_release();
        input_clear_events();
    }
}
fn draw(
    card: &Card,
    controls: &mut ReviewControls,
    audio_field: &mut u32,
    audio_source: &mut u32,
    replay: &mut bool,
) -> bool {
    unsafe {
        let frame = screen_panel().cast::<[u8; 5000]>();
        if !inkboy_render_card_with_media(
            FONTS.as_ptr(),
            card.deck_name,
            card.fields,
            card.layout.as_ptr(),
            controls.answer,
            controls.page,
            &mut controls.pages,
            audio_field,
            audio_source,
            frame,
        ) {
            return false;
        }
        if orientation_rotated() {
            let frame = &mut *frame;
            for i in 0..2500 {
                let left = frame[i];
                let right = frame[4999 - i];
                frame[i] = right.reverse_bits();
                frame[4999 - i] = left.reverse_bits();
            }
        }
        *replay = (*audio_field != NONE || *audio_source != NONE)
            && anki_audio_available(card.fields, *audio_field, *audio_source);
        screen_draw_anki_footer(
            frame,
            controls.answer,
            controls.rating,
            controls.page,
            controls.pages,
            *replay,
        );
        screen_present(true)
    }
}
fn review_deck(deck: *const c_char) {
    let mut now = 0;
    if !unsafe { clock_now(&mut now) } {
        notice(
            c"CLOCK REQUIRED",
            c"SYNC ON WIFI FIRST",
            c"THEN REVIEW OFFLINE",
        );
        return;
    }
    let mut session = MaybeUninit::<Session>::uninit();
    let status = unsafe {
        anki_study_open(
            session.as_mut_ptr(),
            SNAPSHOT.as_ptr(),
            JOURNAL.as_ptr(),
            now,
            inkboy_anki_minutes_west(now),
        )
    };
    if status != 0 {
        notice(c"COLLECTION ERROR", c"SYNC ON WIFI FIRST", c"CHECK SD CARD");
        return;
    }
    let mut session = unsafe { session.assume_init() };
    let mut card = unsafe { MaybeUninit::<Card>::zeroed().assume_init() };
    let mut config = MaybeUninit::<DeckConfig>::uninit();
    let mut held = unsafe { input_buttons() };
    reset_buttons();
    let mut stop = false;
    let mut audio = Audio {
        file: ptr::null_mut(),
        next: 0,
        draining: false,
    };
    while !stop && !unsafe { screen_failed() } {
        unsafe {
            anki_card_clear(&mut card);
        }
        let status = unsafe { anki_study_next(&mut session, deck, &mut card, config.as_mut_ptr()) };
        if status != 0 {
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
        let config = unsafe { config.assume_init_ref() };
        let mut graded = false;
        let mut controls = ReviewControls::default();
        let (mut audio_field, mut audio_source, mut previous_audio, mut previous_source) =
            (NONE, NONE, NONE, NONE);
        let mut replay = false;
        let shown = unsafe { esp_timer_get_time() };
        while !graded && !stop && !unsafe { screen_failed() } {
            if !draw(
                &card,
                &mut controls,
                &mut audio_field,
                &mut audio_source,
                &mut replay,
            ) {
                notice(
                    c"CARD DISPLAY ERROR",
                    c"CHECK FONT FILES",
                    c"REVIEW NOT CHANGED",
                );
                stop = true;
                break;
            }
            if audio_field != previous_audio || audio_source != previous_source {
                unsafe {
                    anki_audio_stop(&mut audio);
                    if replay {
                        anki_audio_play(&mut audio, card.fields, audio_field, audio_source);
                    }
                }
                previous_audio = audio_field;
                previous_source = audio_source;
            }
            let (mut changed, mut submit) = (false, false);
            while !changed && !submit && !stop && !unsafe { screen_failed() } {
                let hardware = unsafe { input_hardware_event() };
                let raw = unsafe { input_buttons() };
                let pressed = raw & !held;
                held = raw;
                let action =
                    controls.step(hardware, pressed, unsafe { esp_timer_get_time() }, unsafe {
                        input_board_idle()
                    });
                if action & 16 != 0 {
                    stop = true;
                    break;
                }
                if action & 1 != 0 {
                    unsafe {
                        anki_audio_stop(&mut audio);
                    }
                    changed = true;
                }
                if action & 2 != 0 {
                    unsafe {
                        anki_audio_stop(&mut audio);
                        screen_draw_anki_footer(
                            screen_panel().cast(),
                            controls.answer,
                            controls.rating,
                            controls.page,
                            controls.pages,
                            replay,
                        );
                    }
                    if !unsafe { screen_present(true) } {
                        stop = true;
                        break;
                    }
                }
                if action & 4 != 0 && replay {
                    unsafe {
                        anki_audio_play(&mut audio, card.fields, audio_field, audio_source);
                    }
                }
                submit = action & 8 != 0;
                let busy = unsafe { screen_service() };
                if busy < 0 {
                    stop = true;
                    break;
                }
                unsafe {
                    anki_audio_poll(&mut audio);
                }
                if !changed && !submit && busy == 0 {
                    unsafe {
                        input_wait(anki_audio_deadline(&audio, esp_timer_get_time() + 30000));
                    }
                }
            }
            if submit {
                unsafe {
                    anki_audio_stop(&mut audio);
                }
                let duration = ((unsafe { esp_timer_get_time() } - shown) / 1000) as u32;
                if !unsafe {
                    anki_study_grade(
                        &mut session,
                        JOURNAL.as_ptr(),
                        &mut card,
                        config,
                        inkboy_anki_current_millis(),
                        controls.rating + 1,
                        duration,
                    )
                } {
                    notice(c"REVIEW UNSAVED", c"CHECK CARD OR SD", c"TRY AGAIN");
                    stop = true;
                } else {
                    graded = true;
                }
            }
        }
    }
    unsafe {
        anki_audio_stop(&mut audio);
        anki_card_clear(&mut card);
        anki_study_close(&mut session);
    }
    reset_buttons();
}

#[repr(C)]
struct DeckMenu {
    names: [*mut c_char; MAX_DECKS],
    items: [*const c_char; MAX_DECKS + 3],
    count: usize,
}
impl DeckMenu {
    fn clear(&mut self) {
        for i in 0..self.count {
            unsafe {
                free(self.names[i].cast());
                free(self.items[i + 1].cast_mut().cast());
            }
        }
        self.count = 0;
        self.names.fill(ptr::null_mut());
        self.items.fill(ptr::null());
    }
    fn load(&mut self) {
        let mut db = ptr::null_mut();
        if unsafe { anki_collection_open(SNAPSHOT.as_ptr(), &mut db) } != 0 {
            return;
        }
        self.load_from(db);
        unsafe {
            sqlite3_close(db);
        }
    }
    fn load_from(&mut self, db: *mut c_void) {
        let sql=c"select d.name COLLATE BINARY,n.mid,c.ord,max(instr(n.flds,'inkboy:v1:')>0 or instr(n.flds,'inkboy:v2:')>0) from decks d join cards c on c.did=d.id join notes n on n.id=c.nid where c.odid=0 group by d.name COLLATE BINARY,n.mid,c.ord order by d.name COLLATE BINARY";
        let Ok(stmt) = (unsafe { Statement::prepare(db, sql, None) }) else {
            return;
        };
        while self.count < MAX_DECKS && stmt.step() == 100 {
            let i = self.count;
            let name = unsafe { sqlite3_column_text(stmt.0, 0) };
            if name.is_null() || unsafe { *name } == 0 {
                continue;
            }
            if i != 0 && unsafe { CStr::from_ptr(name) == CStr::from_ptr(self.names[i - 1]) } {
                continue;
            }
            let ordinal = unsafe { sqlite3_column_int(stmt.0, 2) } as u32;
            let legacy = ordinal == 0 && unsafe { sqlite3_column_int(stmt.0, 3) } != 0;
            let mut metadata = [0; 1024];
            if !legacy
                && !unsafe {
                    anki_template_layout(
                        db,
                        sqlite3_column_int64(stmt.0, 1),
                        ordinal,
                        true,
                        metadata.as_mut_ptr(),
                    )
                }
            {
                continue;
            }
            let filter = unsafe { strdup(name) };
            let label = unsafe { strdup(name) };
            if filter.is_null() || label.is_null() {
                unsafe {
                    free(filter.cast());
                    free(label.cast());
                }
                break;
            }
            let mut pos = label;
            unsafe {
                while *pos != 0 {
                    if *pos == 31 {
                        *pos = b'/' as c_char;
                    }
                    pos = pos.add(1);
                }
                if *label == 27 {
                    *label = b'?' as c_char;
                }
            }
            self.names[i] = filter;
            self.items[i + 1] = label;
            self.count += 1;
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn anki_standalone_open() {
    let mut config = MaybeUninit::<LocalConfig>::uninit();
    if !unsafe { inkboy_anki_setup(config.as_mut_ptr()) } {
        return;
    }
    let mut config = unsafe { config.assume_init() };
    let raw = unsafe { calloc(1, core::mem::size_of::<DeckMenu>()) }.cast::<DeckMenu>();
    if raw.is_null() {
        notice(c"ANKI MEMORY ERROR", c"TRY AGAIN", c"");
    } else {
        let menu = unsafe { &mut *raw };
        let mut selected = 0;
        menu.load();
        while !unsafe { screen_failed() } {
            let sync_index = menu.count + 1;
            menu.items[0] = c"REVIEW ALL".as_ptr();
            menu.items[sync_index] = c"SYNC NOW".as_ptr();
            menu.items[sync_index + 1] = c"\x1bBACK".as_ptr();
            let choice = unsafe {
                menu_choose(
                    c"ANKI".as_ptr(),
                    c"OFFLINE REVIEW".as_ptr(),
                    menu.items.as_ptr(),
                    (sync_index + 2) as u32,
                    &mut selected,
                    ptr::null_mut(),
                )
            };
            if choice < 0 || choice as usize > sync_index {
                break;
            }
            if choice as usize == sync_index {
                menu.clear();
                inkboy_anki_sync_now(&config, true);
                menu.load();
                selected = (menu.count + 1) as u32;
                continue;
            }
            if unsafe { access(SNAPSHOT.as_ptr(), 0) } != 0 {
                notice(
                    c"NO COLLECTION",
                    c"SYNC ON WIFI FIRST",
                    c"THEN REVIEW OFFLINE",
                );
            } else {
                review_deck(if choice == 0 {
                    c"".as_ptr()
                } else {
                    menu.names[choice as usize - 1]
                });
            }
        }
        menu.clear();
        unsafe {
            free(raw.cast());
        }
    }
    inkboy_anki_finish(&mut config);
}
