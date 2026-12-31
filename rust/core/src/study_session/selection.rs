use super::{
    Card, DeckConfig, Entries, MaybeUninit, RawJson, Session, Statement, anki_card_clear,
    anki_collection_card, anki_deck_config_read, anki_record_apply, c_char, c_int, get,
    inkboy_card_supported_layout, integer, number, ptr, sqlite3_bind_text, sqlite3_column_int,
    sqlite3_column_int64,
};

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
fn priority(session: &Session, state: &DeckState, queue: c_int, due: i64) -> i32 {
    let review_limit = state.review_count < state.config.reviews_per_day;
    match queue {
        1 if due <= session.time.now => 0,
        3 if due <= i64::from(session.time.today) && review_limit => 1,
        2 if due <= i64::from(session.time.today) && review_limit => 2,
        0 if state.new_count < state.config.new_per_day && review_limit => 3,
        1 if due <= session.time.now + 1200 => 4,
        _ => i32::MAX,
    }
}
fn supported(session: &Session, id: i64) -> Result<bool, c_int> {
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
    Ok(supported)
}
fn candidate(
    session: &Session,
    stmt: &Statement,
    state: &mut DeckState,
) -> Result<(i64, i64, i32), c_int> {
    let id = unsafe { sqlite3_column_int64(stmt.0, 0) };
    let did = unsafe { sqlite3_column_int64(stmt.0, 1) };
    let mut queue = unsafe { sqlite3_column_int(stmt.0, 2) };
    let mut due = unsafe { sqlite3_column_int64(stmt.0, 3) };
    if did != state.id {
        *state = deck_state(session, did).ok_or(20)?;
    }
    let record = latest(session, id);
    if !record.is_null() {
        let row = get(record, c"card");
        queue = integer(row, 7).ok_or(11)? as c_int;
        due = integer(row, 8).ok_or(11)?;
    }
    Ok((id, due, priority(session, state, queue, due)))
}
unsafe fn load_selected(session: &Session, best_id: i64, card: *mut Card) -> Result<(), c_int> {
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
pub(super) unsafe fn next(
    session: &Session,
    filter: *const c_char,
    card: *mut Card,
    config: *mut DeckConfig,
) -> Result<(), c_int> {
    let stmt = unsafe {
        Statement::prepare(session.db, c"select c.id,c.did,c.queue,c.due from cards c join decks d on \
            d.id=c.did where c.queue between 0 and 3 and c.odid=0 and (?='' or d.name COLLATE BINARY=? or \
            instr(d.name,?||char(31))=1) order by c.did,c.due,c.id", None)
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
        let (id, due, priority) = candidate(session, &stmt, &mut state)?;
        let better = priority < best_priority
            || (priority == best_priority && priority != i32::MAX && due < best_due);
        if better && supported(session, id)? {
            best_priority = priority;
            best_due = due;
            best_id = id;
            unsafe {
                config.write(state.config);
            }
        }
    }
    drop(stmt);
    unsafe { load_selected(session, best_id, card) }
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
