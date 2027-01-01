//! InkBoy's Anki deck picker and offline review UI.
use crate::device_status::{esp_timer_get_time, screen_failed};
use crate::{
    card_layout::{RenderOutputs, RenderRequest, render_card_shaded},
    collection::{Card, anki_collection_open},
    deck_config::Statement,
    font::{BODY_BYTES, orient_body},
    frame::orientation_rotated,
    review_controls::{Action, Rating, ReviewControls},
    study_session::{ReviewCard, ReviewSession},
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
use crate::anki_audio::Audio;
use crate::local_config::LocalConfig;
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
    fn fread(buffer: *mut c_void, size: usize, count: usize, file: *mut c_void) -> usize;
    fn ferror(file: *mut c_void) -> c_int;
    fn fprintf(file: *mut c_void, format: *const c_char, ...) -> c_int;
    fn fflush(file: *mut c_void) -> c_int;
    fn fileno(file: *mut c_void) -> c_int;
    fn fsync(fd: c_int) -> c_int;
    fn inkboy_anki_minutes_west(seconds: i64) -> c_int;
    fn inkboy_anki_current_millis() -> i64;
    fn clock_now(now: *mut i64) -> bool;
    fn screen_card_buffer() -> *mut u8;
    fn screen_use_card_shades(enabled: bool, rotated: bool);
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
    fn input_buttons() -> u8;
    fn input_wait_release();
    fn input_clear_events();
    fn input_hardware_event() -> u32;
    fn input_board_idle() -> bool;
    fn input_wait(deadline: i64);
    fn access(path: *const c_char, mode: c_int) -> c_int;
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
    fn strdup(value: *const c_char) -> *mut c_char;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_column_text(stmt: *mut c_void, column: c_int) -> *const c_char;
    fn sqlite3_column_int(stmt: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_int64(stmt: *mut c_void, column: c_int) -> i64;
}
fn notice(title: &CStr, first: &CStr, second: &CStr) {
    // SAFETY: the synchronous notice borrows the three live CStr arguments on the UI thread.
    unsafe {
        screen_use_card_shades(false, false);
        menu_notice(title.as_ptr(), first.as_ptr(), second.as_ptr());
    }
}

mod sync;
use sync::inkboy_anki_setup;
use sync::{inkboy_anki_finish, inkboy_anki_sync_now};
mod menu;
pub use menu::anki_standalone_open;
mod review;
use review::review_deck;

fn rotate_mono(frame: &mut [u8; 5000]) {
    for i in 0..2500 {
        let left = frame[i];
        let right = frame[4999 - i];
        frame[i] = right.reverse_bits();
        frame[4999 - i] = left.reverse_bits();
    }
}

fn draw(
    card: &Card,
    controls: &mut ReviewControls,
    audio_field: &mut u32,
    audio_source: &mut u32,
    replay: &mut bool,
) -> bool {
    // SAFETY: the review keeps its copied fields and terminated layout alive. The UI alone
    // writes PANEL (5000 bytes) and optional SHADES (8800 bytes) until screen_present.
    // Page and playback outputs come from independent mutable borrows.
    unsafe {
        let frame = screen_panel().cast::<[u8; 5000]>();
        // The UI owns both buffers between synchronous presenter calls.
        screen_use_card_shades(false, false);
        let mut shades = screen_card_buffer().cast::<[u8; BODY_BYTES]>().as_mut();
        if !render_card_shaded(
            RenderRequest {
                directory: FONTS.as_ptr(),
                fields: card.fields,
                explicit: card.layout.as_ptr(),
                answer: controls.answer,
                page: controls.page,
            },
            RenderOutputs {
                pages: &mut controls.pages,
                audio: audio_field,
                audio_source,
            },
            frame,
            shades.as_deref_mut(),
        ) {
            return false;
        }
        let rotated = orientation_rotated();
        if let Some(body) = shades {
            if orient_body(body, rotated) {
                screen_use_card_shades(true, rotated);
            }
        }
        if rotated {
            rotate_mono(&mut *frame);
        }
        *replay = (*audio_field != NONE || *audio_source != NONE)
            && !card.fields.is_null()
            && Audio::available(CStr::from_ptr(card.fields), *audio_field, *audio_source);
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
#[cfg(target_arch = "xtensa")]
pub(crate) mod platform;
