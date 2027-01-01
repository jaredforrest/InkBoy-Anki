use super::{
    Database, Json, MAX_REVIEWS, Pending, RawJson, State, add_leech_note, c_char, c_int,
    c_void, cJSON_GetArraySize, cJSON_IsArray, cJSON_IsObject, cJSON_ParseWithLength, cards,
    deck_deltas, duplicate, find_row, integer, journal, number, truth,
};
use crate::deck_wire::ReviewDelta;

fn log_status(db: *mut c_void, row: RawJson) -> i32 {
    // SAFETY: The parent record retains the row and the type check precedes array access.
    if !unsafe { cJSON_IsArray(row) != 0 && cJSON_GetArraySize(row) == 9 } {
        return -1;
    }
    let mut values = [0; 9];
    for (i, value) in values.iter_mut().enumerate() {
        let Some(n) = integer(row, i as c_int) else {
            return -1;
        };
        *value = n;
    }
    // SAFETY: The pending sync owns the open database while matching these nine copied values.
    match unsafe { crate::study_session::stored_revlog(db, values[0], |i| Some(values[i as usize])) } {
        Some(found) => i32::from(found),
        None => -1,
    }
}
fn apply_record(p: &Pending, card: RawJson, log: RawJson, change: &cards::Update) -> Option<()> {
    let logs = p.logs.as_ref()?;
    if !find_row(logs.0, change.log_id, false).is_null() {
        return None;
    }
    change.apply(p, card)?;
    logs.push(duplicate(log)?)?;
    Some(())
}
fn collect(p: &mut Pending, data: *const c_void, length: usize) -> Option<()> {
    // SAFETY: The journal lends exactly length readable bytes for this synchronous parse.
    let record = Json::new(unsafe { cJSON_ParseWithLength(data.cast(), length) })?;
    // SAFETY: The owned parsed record remains live through the type test.
    if unsafe { cJSON_IsObject(record.0) } == 0 {
        return None;
    }
    let log = record.get(c"revlog");
    let status = log_status(p.db, log);
    if status != 0 || p.confirm_only {
        return (status == 1).then_some(());
    }
    if p.count >= MAX_REVIEWS {
        return Some(());
    }
    merge(p, &record, log)
}
fn merge(p: &mut Pending, record: &Json, log: RawJson) -> Option<()> {
    let card = record.get(c"card");
    let change = cards::Update::parse(card, log)?;
    let day = u32::try_from(number(record.get(c"day"))?).ok()?;
    let new_delta = u32::try_from(number(record.get(c"new"))?).ok()?;
    let review_delta = u32::try_from(number(record.get(c"review"))?).ok()?;
    let duration = u32::try_from(integer(log, 7)?).ok()?;
    if new_delta > 1 || review_delta > 1 {
        return None;
    }
    apply_record(p, card, log, &change)?;
    deck_deltas(
        p,
        change.deck_id,
        ReviewDelta {
            day,
            new_delta,
            review_delta,
            milliseconds: duration,
            mtime: change.stamp,
        },
    )?;
    if truth(record.get(c"leech")) {
        add_leech_note(p, change.note_id, change.stamp)?;
    }
    p.count += 1;
    Some(())
}
unsafe extern "C" fn collect_record(
    context: *mut c_void,
    data: *const c_void,
    length: usize,
) -> bool {
    // SAFETY: The journal invokes this visitor serially with the exclusive Pending pointer passed below.
    collect(unsafe { &mut *context.cast::<Pending>() }, data, length).is_some()
}
pub(super) fn scan(p: &mut Pending, journal_path: *const c_char) -> bool {
    let mut valid = 0;
    // SAFETY: The path outlives the scan, the callback borrows p synchronously and valid is disjoint.
    unsafe {
        journal::anki_journal_scan(
            journal_path,
            Some(collect_record),
            (p as *mut Pending).cast(),
            &mut valid,
        ) == State::Ok
    }
}
/// # Safety
/// Paths must be valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_sync_confirm(
    snapshot: *const c_char,
    journal: *const c_char,
) -> bool {
    // SAFETY: The confirmation caller lends the terminated snapshot path through opening.
    let Some(db) = (unsafe { Database::open(snapshot) }) else {
        return false;
    };
    let Some(mut p) = Pending::new(db.0, true) else {
        return false;
    };
    scan(&mut p, journal)
}
