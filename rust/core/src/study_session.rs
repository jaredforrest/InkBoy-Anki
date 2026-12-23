//! Offline study session, including pending reviews and durable grading.
use crate::{
    card_layout::inkboy_card_supported_layout,
    collection::{Card, anki_card_clear, anki_collection_card, anki_collection_open},
    deck_config::{DeckConfig, Statement, anki_deck_config_read},
    fsrs::{self, Memory},
    journal::{self, State},
    review_record::{
        Json, RawJson, anki_record_apply, anki_review_record, cJSON_Delete,
        cJSON_DeleteItemFromObjectCaseSensitive, cJSON_GetArrayItem, cJSON_GetArraySize,
        cJSON_GetNumberValue, cJSON_GetObjectItemCaseSensitive, cJSON_IsArray, cJSON_IsNumber,
        cJSON_IsObject, cJSON_Parse, cJSON_PrintUnformatted, cJSON_free,
    },
    scheduler::{Config, Time},
    study_time::anki_study_time,
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    mem::{ManuallyDrop, MaybeUninit},
    ptr,
};

#[repr(C)]
pub struct Session {
    db: *mut c_void,
    pending: RawJson,
    time: Time,
    offset_minutes_west: c_int,
}
crate::target_abi::layout!(Session, ANKI_STUDY_SESSION_T_SIZE, ANKI_STUDY_SESSION_T_ALIGN,
    db => ANKI_STUDY_SESSION_T_db,
    pending => ANKI_STUDY_SESSION_T_pending,
    time => ANKI_STUDY_SESSION_T_time,
    offset_minutes_west => ANKI_STUDY_SESSION_T_offset_minutes_west,
);
#[repr(C)]
struct Node {
    next: *mut Node,
    previous: *mut Node,
    child: *mut Node,
}
#[cfg(target_arch = "xtensa")]
const _: () = {
    use crate::target_abi::sdk;
    assert!(core::mem::offset_of!(Node, next) == sdk::CJSON_next);
    assert!(core::mem::offset_of!(Node, previous) == sdk::CJSON_prev);
    assert!(core::mem::offset_of!(Node, child) == sdk::CJSON_child);
};

pub(crate) struct Entries(*mut Node);
impl Entries {
    pub(crate) unsafe fn new(array: RawJson) -> Self {
        if array.is_null() {
            Self(ptr::null_mut())
        } else {
            Self(unsafe { (*array.cast::<Node>()).child })
        }
    }
}
impl Iterator for Entries {
    type Item = RawJson;
    fn next(&mut self) -> Option<RawJson> {
        if self.0.is_null() {
            return None;
        }
        let raw = self.0;
        self.0 = unsafe { (*raw).next };
        Some(raw.cast())
    }
}

unsafe extern "C" {
    fn cJSON_ParseWithLength(bytes: *const c_char, length: usize) -> RawJson;
    fn sqlite3_exec(
        db: *mut c_void,
        sql: *const c_char,
        callback: Option<
            unsafe extern "C" fn(*mut c_void, c_int, *mut *mut c_char, *mut *mut c_char) -> c_int,
        >,
        context: *mut c_void,
        error: *mut *mut c_char,
    ) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_bind_text(
        stmt: *mut c_void,
        index: c_int,
        text: *const c_char,
        length: c_int,
        destructor: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int;
    fn sqlite3_column_int(stmt: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_int64(stmt: *mut c_void, column: c_int) -> i64;
    fn free(memory: *mut c_void);
    fn powf(x: f32, y: f32) -> f32;
    fn expf(x: f32) -> f32;
    fn expm1f(x: f32) -> f32;
}

pub(crate) fn number(raw: RawJson) -> Option<i64> {
    if unsafe { cJSON_IsNumber(raw) } == 0 {
        return None;
    }
    let value = unsafe { cJSON_GetNumberValue(raw) };
    if !value.is_finite() || value.abs() > 9007199254740991.0 || (value as i64) as f64 != value {
        None
    } else {
        Some(value as i64)
    }
}
pub(crate) fn get(raw: RawJson, key: &CStr) -> RawJson {
    unsafe { cJSON_GetObjectItemCaseSensitive(raw, key.as_ptr()) }
}
pub(crate) fn item(raw: RawJson, index: c_int) -> RawJson {
    unsafe { cJSON_GetArrayItem(raw, index) }
}
pub(crate) fn integer(raw: RawJson, index: c_int) -> Option<i64> {
    number(item(raw, index))
}
fn pending(session: &Session) -> ManuallyDrop<Json> {
    ManuallyDrop::new(Json(session.pending))
}

unsafe extern "C" fn load_pending(
    context: *mut c_void,
    data: *const c_void,
    length: usize,
) -> bool {
    let session = unsafe { &mut *context.cast::<Session>() };
    let Some(record) = Json::new(unsafe { cJSON_ParseWithLength(data.cast(), length) }) else {
        return false;
    };
    if unsafe { cJSON_IsObject(record.0) } == 0 {
        return false;
    }
    let revlog = record.get(c"revlog");
    if unsafe { cJSON_IsArray(revlog) } == 0 || unsafe { cJSON_GetArraySize(revlog) } != 9 {
        return false;
    }
    let Some(id) = integer(revlog, 0) else {
        return false;
    };
    let Ok(stmt) =
        (unsafe { Statement::prepare(session.db, c"select * from revlog where id=?", Some(id)) })
    else {
        return false;
    };
    match stmt.step() {
        100 => (0..9).all(|i| {
            i == 2 || integer(revlog, i) == Some(unsafe { sqlite3_column_int64(stmt.0, i) })
        }),
        101 => pending(session).push(record).is_some(),
        _ => false,
    }
}
/// # Safety
/// Session must be writable and paths valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_study_open(
    session: *mut Session,
    snapshot: *const c_char,
    journal: *const c_char,
    now: i64,
    offset: c_int,
) -> c_int {
    if session.is_null() || snapshot.is_null() || journal.is_null() {
        return 21;
    }
    unsafe {
        ptr::write_bytes(session, 0, 1);
    }
    let s = unsafe { &mut *session };
    let status = unsafe { anki_collection_open(snapshot, &mut s.db) };
    if status != 0 {
        return status;
    }
    let status = unsafe {
        sqlite3_exec(
            s.db,
            c"pragma cache_size=-1024".as_ptr(),
            None,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    if status != 0 {
        unsafe {
            anki_study_close(session);
        }
        return status;
    }
    s.offset_minutes_west = offset;
    s.pending = Json::array().map_or(ptr::null_mut(), Json::into_raw);
    let clock_ok =
        unsafe { Statement::prepare(s.db, c"select mod from col", None) }.is_ok_and(|stmt| {
            stmt.step() == 100 && unsafe { sqlite3_column_int64(stmt.0, 0) } / 1000 <= now + 180
        });
    let mut valid = 0;
    if s.pending.is_null()
        || !clock_ok
        || !unsafe { anki_study_time(s.db, now, offset, 0, &mut s.time) }
        || unsafe { journal::anki_journal_recover_tail(journal) } != State::Ok
        || unsafe {
            journal::anki_journal_scan(journal, Some(load_pending), session.cast(), &mut valid)
        } != State::Ok
    {
        unsafe {
            anki_study_close(session);
        }
        return 11;
    }
    0
}
/// # Safety
/// Session must be initialized or zeroed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_study_close(session: *mut Session) {
    if session.is_null() {
        return;
    }
    unsafe {
        cJSON_Delete((*session).pending);
        if !(*session).db.is_null() {
            sqlite3_close((*session).db);
        }
        ptr::write_bytes(session, 0, 1);
    }
}
fn latest(session: &Session, id: i64) -> RawJson {
    unsafe { Entries::new(session.pending) }
        .filter(|&record| integer(get(record, c"card"), 0) == Some(id))
        .last()
        .unwrap_or(ptr::null_mut())
}
#[derive(Default)]
struct DeckState {
    id: i64,
    config: DeckConfig,
    new_count: u32,
    review_count: u32,
}
fn deck_state(session: &Session, id: i64) -> Option<DeckState> {
    let mut state = DeckState {
        id,
        ..DeckState::default()
    };
    if unsafe { anki_deck_config_read(session.db, id, &mut state.config) } != 0 {
        return None;
    }
    if state.config.last_day_studied == session.time.today {
        state.new_count = state.config.new_studied;
        state.review_count = state.config.review_studied;
    }
    for record in unsafe { Entries::new(session.pending) } {
        if integer(get(record, c"card"), 2) == Some(id)
            && number(get(record, c"day")) == Some(i64::from(session.time.today))
            && let (Some(n), Some(r)) =
                (number(get(record, c"new")), number(get(record, c"review")))
        {
            state.new_count = state.new_count.wrapping_add(n as u32);
            state.review_count = state.review_count.wrapping_add(r as u32);
        }
    }
    Some(state)
}
unsafe fn next(
    session: &Session,
    filter: *const c_char,
    card: *mut Card,
    config: *mut DeckConfig,
) -> Result<(), c_int> {
    let stmt = unsafe {
        Statement::prepare(session.db,c"select c.id,c.did,c.queue,c.due from cards c join decks d on d.id=c.did where c.queue between 0 and 3 and c.odid=0 and (?='' or d.name COLLATE BINARY=? or instr(d.name,?||char(31))=1) order by c.did,c.due,c.id",None)
    }?;
    let filter = if filter.is_null() {
        c"".as_ptr()
    } else {
        filter
    };
    for index in 1..=3 {
        let status = unsafe { sqlite3_bind_text(stmt.0, index, filter, -1, None) };
        if status != 0 {
            return Err(status);
        }
    }
    let mut state = DeckState::default();
    let (mut best_priority, mut best_due, mut best_id) = (i32::MAX, i64::MAX, 0);
    loop {
        match stmt.step() {
            101 => break,
            100 => (),
            other => return Err(other),
        }
        let id = unsafe { sqlite3_column_int64(stmt.0, 0) };
        let did = unsafe { sqlite3_column_int64(stmt.0, 1) };
        let mut queue = unsafe { sqlite3_column_int(stmt.0, 2) };
        let mut due = unsafe { sqlite3_column_int64(stmt.0, 3) };
        if did != state.id {
            state = deck_state(session, did).ok_or(20)?;
        }
        let record = latest(session, id);
        if !record.is_null() {
            let row = get(record, c"card");
            queue = integer(row, 7).ok_or(11)? as c_int;
            due = integer(row, 8).ok_or(11)?;
        }
        let review_limit = state.review_count < state.config.reviews_per_day;
        let priority = if queue == 1 && due <= session.time.now {
            0
        } else if queue == 3 && due <= i64::from(session.time.today) && review_limit {
            1
        } else if queue == 2 && due <= i64::from(session.time.today) && review_limit {
            2
        } else if queue == 0 && state.new_count < state.config.new_per_day && review_limit {
            3
        } else if queue == 1 && due <= session.time.now + 1200 {
            4
        } else {
            i32::MAX
        };
        if priority < best_priority
            || (priority == best_priority && priority != i32::MAX && due < best_due)
        {
            let mut candidate = MaybeUninit::<Card>::uninit();
            let status = unsafe { anki_collection_card(session.db, id, candidate.as_mut_ptr()) };
            if status != 0 {
                return Err(status);
            }
            let mut candidate = unsafe { candidate.assume_init() };
            let supported = (candidate.layout[0] != 0 || candidate.ordinal == 0)
                && unsafe {
                    inkboy_card_supported_layout(
                        candidate.deck_name,
                        candidate.fields,
                        candidate.layout.as_ptr(),
                    )
                };
            unsafe {
                anki_card_clear(&mut candidate);
            }
            if supported {
                best_priority = priority;
                best_due = due;
                best_id = id;
                unsafe {
                    config.write(state.config);
                }
            }
        }
    }
    drop(stmt);
    if best_id == 0 {
        return Err(12);
    }
    let status = unsafe { anki_collection_card(session.db, best_id, card) };
    if status != 0 {
        return Err(status);
    }
    let record = latest(session, best_id);
    if !record.is_null() && !unsafe { anki_record_apply(record, card) } {
        unsafe {
            anki_card_clear(card);
        }
        return Err(11);
    }
    Ok(())
}
/// # Safety
/// Session must be open; outputs must be writable; optional filter is a C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_study_next(
    session: *mut Session,
    filter: *const c_char,
    card: *mut Card,
    config: *mut DeckConfig,
) -> c_int {
    let Some(session) = (unsafe { session.as_ref() }) else {
        return 21;
    };
    if session.db.is_null() || card.is_null() || config.is_null() {
        return 21;
    }
    match unsafe { next(session, filter, card, config) } {
        Ok(()) => 0,
        Err(status) => status,
    }
}
fn recover_memory(session: &Session, card: &mut Card, config: &Config) -> Option<()> {
    if !config.fsrs_enabled || card.kind == 0 {
        return Some(());
    }
    let data = if card.data.is_null() || unsafe { *card.data } == 0 {
        Json::object()?
    } else {
        Json::new(unsafe { cJSON_Parse(card.data) })?
    };
    if unsafe { cJSON_IsObject(data.0) } == 0 {
        return None;
    }
    if unsafe { cJSON_IsNumber(data.get(c"s")) } != 0
        && unsafe { cJSON_IsNumber(data.get(c"d")) } != 0
    {
        return Some(());
    }
    let stmt = unsafe {
        Statement::prepare(
            session.db,
            c"select id,ease from revlog where cid=? and ease between 1 and 4 order by id",
            Some(card.id),
        )
    }
    .ok()?;
    let (mut memory, mut previous_day) = (None, 0);
    loop {
        match stmt.step() {
            101 => break,
            100 => (),
            _ => return None,
        }
        let stamp = unsafe { sqlite3_column_int64(stmt.0, 0) } / 1000;
        let mut time = Time::default();
        if !unsafe { anki_study_time(session.db, stamp, session.offset_minutes_west, 0, &mut time) }
        {
            continue;
        }
        let days = if memory.is_some() {
            time.today.saturating_sub(previous_day)
        } else {
            0
        };
        memory =
            Some(fsrs::next(
                &config.weights,
                memory,
                days,
                unsafe { sqlite3_column_int(stmt.0, 1) } as u32,
            )?);
        previous_day = time.today;
    }
    let memory = memory.unwrap_or_else(|| {
        let w = &config.weights;
        let decay = -w[20];
        let factor = unsafe { powf(0.9, 1. / decay) } - 1.;
        let stability =
            0.0001_f32.max(card.interval as f32 * factor / (unsafe { powf(0.9, 1. / decay) } - 1.));
        let ease = if card.factor != 0 {
            card.factor as f32 / 1000.
        } else {
            2.5
        };
        let denominator = unsafe { expf(w[8]) * powf(stability, -w[9]) * expm1f(0.1 * w[10]) };
        let difficulty = (11. - (ease - 1.) / denominator).max(1.).min(10.);
        Memory {
            stability,
            difficulty,
        }
    });
    if !memory.stability.is_finite() || !memory.difficulty.is_finite() {
        return None;
    }
    unsafe {
        cJSON_DeleteItemFromObjectCaseSensitive(data.0, c"s".as_ptr());
        cJSON_DeleteItemFromObjectCaseSensitive(data.0, c"d".as_ptr());
    }
    data.add(c"s", Json::number(memory.stability as f64)?)?;
    data.add(c"d", Json::number(memory.difficulty as f64)?)?;
    let encoded = unsafe { cJSON_PrintUnformatted(data.0) };
    if encoded.is_null() {
        return None;
    }
    unsafe {
        free(card.data.cast());
    }
    card.data = encoded;
    Some(())
}
fn grade(
    session: &mut Session,
    journal: *const c_char,
    card: &mut Card,
    config: &DeckConfig,
    review_id: i64,
    rating: u32,
    mut duration: u32,
) -> Option<()> {
    recover_memory(session, card, &config.scheduler)?;
    let data = if card.data.is_null() || unsafe { *card.data } == 0 {
        None
    } else {
        Json::new(unsafe { cJSON_Parse(card.data) })
    };
    let mut last_review = data
        .as_ref()
        .and_then(|d| number(d.get(c"lrt")))
        .unwrap_or(0);
    if last_review == 0 && card.kind != 0 {
        if let Ok(stmt) = unsafe {
            Statement::prepare(
                session.db,
                c"select max(id) from revlog where cid=?",
                Some(card.id),
            )
        } {
            if stmt.step() == 100 {
                last_review = unsafe { sqlite3_column_int64(stmt.0, 0) } / 1000;
            }
        } else {
            return None;
        }
    }
    let now = review_id / 1000;
    let mut time = Time::default();
    if now < session.time.now
        || !unsafe {
            anki_study_time(
                session.db,
                now,
                session.offset_minutes_west,
                last_review,
                &mut time,
            )
        }
    {
        return None;
    }
    if config.cap_answer_seconds != 0 && duration / 1000 > config.cap_answer_seconds {
        duration = config.cap_answer_seconds * 1000;
    }
    let record = Json::new(unsafe {
        anki_review_record(card, &config.scheduler, &time, review_id, rating, duration)
    })?;
    let payload = unsafe { cJSON_PrintUnformatted(record.0) };
    if payload.is_null() {
        return None;
    }
    let length = unsafe { CStr::from_ptr(payload) }.to_bytes().len();
    let ok = unsafe { journal::anki_journal_append(journal, payload.cast(), length) } == State::Ok;
    unsafe {
        cJSON_free(payload.cast());
    }
    if !ok {
        return None;
    }
    pending(session).push(record)?;
    session.time = time;
    Some(())
}
/// # Safety
/// Session must be open, card and config valid, journal a C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_study_grade(
    session: *mut Session,
    journal: *const c_char,
    card: *mut Card,
    config: *const DeckConfig,
    review_id: i64,
    rating: u32,
    duration: u32,
) -> bool {
    let (Some(session), Some(card), Some(config)) =
        (unsafe { (session.as_mut(), card.as_mut(), config.as_ref()) })
    else {
        return false;
    };
    !session.db.is_null()
        && !journal.is_null()
        && grade(session, journal, card, config, review_id, rating, duration).is_some()
}

/// Owned reviewer session used by the firmware UI. The C ABI remains available
/// for external compatibility tests; Rust callers receive owned values.
#[cfg(all(feature = "app", target_arch = "xtensa"))]
pub(crate) struct ReviewSession<'a> {
    inner: Session,
    journal: &'a CStr,
}

#[cfg(all(feature = "app", target_arch = "xtensa"))]
pub(crate) struct ReviewCard {
    pub(crate) card: Card,
    config: DeckConfig,
}

#[cfg(all(feature = "app", target_arch = "xtensa"))]
impl ReviewCard {
    fn empty() -> Self {
        // SAFETY: Card consists solely of integers, C strings represented by
        // nullable pointers and an array of bytes, so zero is an empty card.
        Self {
            card: unsafe { MaybeUninit::zeroed().assume_init() },
            config: DeckConfig::default(),
        }
    }
}

#[cfg(all(feature = "app", target_arch = "xtensa"))]
impl Drop for ReviewCard {
    fn drop(&mut self) {
        // SAFETY: This object owns the card's allocated strings.
        unsafe {
            anki_card_clear(&mut self.card);
        }
    }
}

#[cfg(all(feature = "app", target_arch = "xtensa"))]
impl<'a> ReviewSession<'a> {
    pub(crate) fn open(
        snapshot: &CStr,
        journal: &'a CStr,
        now: i64,
        offset: c_int,
    ) -> Result<Self, c_int> {
        let mut inner = MaybeUninit::<Session>::uninit();
        // SAFETY: The FFI initializes the session on success, and handles cleanup on failure.
        let status = unsafe {
            anki_study_open(
                inner.as_mut_ptr(),
                snapshot.as_ptr(),
                journal.as_ptr(),
                now,
                offset,
            )
        };
        if status != 0 {
            return Err(status);
        }
        Ok(Self {
            inner: unsafe { inner.assume_init() },
            journal,
        })
    }

    pub(crate) fn next(&mut self, filter: &CStr) -> Result<ReviewCard, c_int> {
        let mut card = ReviewCard::empty();
        // SAFETY: The session is open and both outputs are valid writable Rust objects.
        unsafe {
            next(
                &self.inner,
                filter.as_ptr(),
                &mut card.card,
                &mut card.config,
            )
        }?;
        Ok(card)
    }

    pub(crate) fn grade(
        &mut self,
        card: &mut ReviewCard,
        at: i64,
        rating: crate::review_controls::Rating,
        duration: u32,
    ) -> bool {
        grade(
            &mut self.inner,
            self.journal.as_ptr(),
            &mut card.card,
            &card.config,
            at,
            rating as u32,
            duration,
        )
        .is_some()
    }
}

#[cfg(all(feature = "app", target_arch = "xtensa"))]
impl Drop for ReviewSession<'_> {
    fn drop(&mut self) {
        // SAFETY: The session owns the open database and pending records.
        unsafe {
            anki_study_close(&mut self.inner);
        }
    }
}
