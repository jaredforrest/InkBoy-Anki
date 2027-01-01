//! Decode persisted Anki deck settings and FSRS configuration.
use crate::{
    protobuf::{Field, Reader, proto_float},
    scheduler::Config,
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    slice,
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DeckConfig {
    pub scheduler: Config,
    pub new_per_day: u32,
    pub reviews_per_day: u32,
    pub bury_new: bool,
    pub bury_reviews: bool,
    pub bury_learning: bool,
    pub cap_answer_seconds: u32,
    pub config_id: i64,
    pub last_day_studied: u32,
    pub new_studied: u32,
    pub review_studied: u32,
    pub milliseconds_studied: u32,
}
crate::target_abi::layout!(DeckConfig, ANKI_DECK_CONFIG_T_SIZE, ANKI_DECK_CONFIG_T_ALIGN,
    scheduler => ANKI_DECK_CONFIG_T_scheduler,
    new_per_day => ANKI_DECK_CONFIG_T_new_per_day,
    reviews_per_day => ANKI_DECK_CONFIG_T_reviews_per_day,
    bury_new => ANKI_DECK_CONFIG_T_bury_new,
    bury_reviews => ANKI_DECK_CONFIG_T_bury_reviews,
    bury_learning => ANKI_DECK_CONFIG_T_bury_learning,
    cap_answer_seconds => ANKI_DECK_CONFIG_T_cap_answer_seconds,
    config_id => ANKI_DECK_CONFIG_T_config_id,
    last_day_studied => ANKI_DECK_CONFIG_T_last_day_studied,
    new_studied => ANKI_DECK_CONFIG_T_new_studied,
    review_studied => ANKI_DECK_CONFIG_T_review_studied,
    milliseconds_studied => ANKI_DECK_CONFIG_T_milliseconds_studied,
);
pub(crate) fn reader(bytes: &[u8]) -> Reader {
    Reader {
        cursor: bytes.as_ptr(),
        end: bytes.as_ptr_range().end,
    }
}
pub(crate) fn field() -> Field {
    Field::default()
}
pub(crate) fn fields(bytes: &[u8], mut callback: impl FnMut(&Field) -> Option<()>) -> Option<()> {
    let mut r = reader(bytes);
    let mut f = field();
    loop {
        // SAFETY: the input slice outlives all field callbacks and each decode overwrites only local f.
        match unsafe { r.next(&mut f) } {
            0 => return Some(()),
            1 => callback(&f)?,
            _ => return None,
        }
    }
}
fn id(bytes: &[u8]) -> Option<i64> {
    let mut r = reader(bytes);
    let mut f = field();
    // SAFETY: reader is bounded by the borrowed kind blob for the entire search.
    while unsafe { r.next(&mut f) } > 0 {
        if f.field == 2 {
            return None;
        }
        if f.field != 1 || f.wire != 2 {
            continue;
        }
        let mut nested = Reader {
            cursor: f.bytes,
            // SAFETY: wire type two was decoded only after checking the length against the remaining blob.
            end: unsafe { f.bytes.add(f.length) },
        };
        // SAFETY: nested copied both bounds before f was reused and still refers to the original blob.
        while unsafe { nested.next(&mut f) } > 0 {
            if f.field == 1 && f.wire == 0 && f.integer <= i64::MAX as u64 {
                return (f.integer > 0).then_some(f.integer as i64);
            }
        }
        return None;
    }
    None
}

mod settings;
use settings::settings;
mod database;
pub(crate) use database::Statement;
pub use database::anki_deck_config_read;
