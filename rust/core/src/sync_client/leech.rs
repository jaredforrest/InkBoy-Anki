use super::{
    CStr, Json, Pending, Statement, c_char, find_row, free, malloc, ptr, sqlite3_column_int64,
    sqlite3_column_text, string,
};

fn add_tag(tags: &[u8]) -> Option<Json> {
    let size = tags.len().checked_add(9)?;
    // SAFETY: The checked length reserves the existing text, optional space, tag and terminator.
    let updated = unsafe { malloc(size) }.cast::<u8>();
    if updated.is_null() {
        return None;
    }
    // SAFETY: The fresh allocation fits both copies, and string duplicates the result before release.
    let tag = unsafe {
        ptr::copy_nonoverlapping(tags.as_ptr(), updated, tags.len());
        let mut used = tags.len();
        if tags.last() != Some(&b' ') {
            updated.add(used).write(b' ');
            used += 1;
        }
        ptr::copy_nonoverlapping(c"leech ".as_ptr().cast(), updated.add(used), 7);
        let tag = string(updated.cast());
        free(updated.cast());
        tag
    }?;
    Some(tag)
}
struct NoteText {
    guid: *const c_char,
    fields: *const c_char,
}
fn note_row(
    stmt: &Statement,
    note_id: i64,
    stamp: i64,
    NoteText { guid, fields }: NoteText,
    tag: Json,
) -> Option<Json> {
    let note = Json::array()?;
    // SAFETY: The live note row projects model ID and modification time at columns one and two.
    let (model, modified) = unsafe {
        (sqlite3_column_int64(stmt.0, 1), sqlite3_column_int64(stmt.0, 2))
    };
    for value in [
        Json::number(note_id as f64)?,
        string(guid)?,
        Json::number(model as f64)?,
        Json::number(stamp.max(modified) as f64)?,
        Json::number(-1.)?,
        tag,
        string(fields)?,
        string(c"".as_ptr())?,
        string(c"".as_ptr())?,
        Json::number(0.)?,
        string(c"".as_ptr())?,
    ] {
        note.push(value)?;
    }
    Some(note)
}
pub(super) fn add_leech_note(p: &Pending, note_id: i64, stamp: i64) -> Option<()> {
    let notes = p.notes.as_ref()?;
    if !find_row(notes.0, note_id, false).is_null() {
        return Some(());
    }
    // SAFETY: The pending sync retains the connection and the note identifier is bound by value.
    let stmt = unsafe {
        Statement::prepare(
            p.db,
            c"select guid,mid,mod,tags,flds from notes where id=?",
            Some(note_id),
        )
    }
    .ok()?;
    match stmt.step() {
        101 => return Some(()),
        100 => (),
        _ => return None,
    }
    // SAFETY: The five-column note query is on a row. All text is copied before stmt is finalized.
    let (tags, guid, fields) = unsafe {
        (
            sqlite3_column_text(stmt.0, 3),
            sqlite3_column_text(stmt.0, 0),
            sqlite3_column_text(stmt.0, 4),
        )
    };
    if tags.is_null() || guid.is_null() || fields.is_null() {
        return None;
    }
    // SAFETY: The active row owns terminated tag text and the statement remains at this row.
    let tags = unsafe { CStr::from_ptr(tags) }.to_bytes();
    if tags
        .split(|&b| b == b' ')
        .any(|tag| tag.eq_ignore_ascii_case(b"leech"))
    {
        return Some(());
    }
    let tag = add_tag(tags)?;
    let note = note_row(&stmt, note_id, stamp, NoteText { guid, fields }, tag)?;
    notes.push(note)
}
