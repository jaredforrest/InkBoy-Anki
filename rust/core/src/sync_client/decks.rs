use super::{
    CStr, Json, Pending, Statement, anki_deck_add_review, anki_deck_wire, c_int, find_row,
    sqlite3_bind_text, sqlite3_column_int64, sqlite3_column_text,
};
use crate::deck_wire::ReviewDelta;

fn apply_parent(p: &Pending, prefix: &[u8], change: ReviewDelta) -> Option<()> {
    // SAFETY: The pending session retains the open snapshot and this fixed query takes one text parameter.
    let parent = unsafe {
        Statement::prepare(
            p.db,
            c"select id from decks where name=? collate binary",
            None,
        )
    }
    .ok()?;
    // SAFETY: The exact-length prefix remains borrowed until the statement is stepped and finalized here.
    if unsafe {
        sqlite3_bind_text(
            parent.0,
            1,
            prefix.as_ptr().cast(),
            c_int::try_from(prefix.len()).ok()?,
            None,
        )
    } != 0
    {
        return None;
    }
    match parent.step() {
        // SAFETY: The active parent row projects its identifier at index zero.
        100 => add_deck_delta(p, unsafe { sqlite3_column_int64(parent.0, 0) }, change),
        101 => Some(()),
        _ => None,
    }
}
fn add_deck_delta(p: &Pending, id: i64, change: ReviewDelta) -> Option<()> {
    let decks = p.decks.as_ref()?;
    let mut deck = find_row(decks.0, id, true);
    if deck.is_null() {
        // SAFETY: The pending session retains its open database during the lookup and adopts the returned object.
        let json = Json::new(unsafe { anki_deck_wire(p.db, id) })?;
        deck = json.0;
        decks.push(json)?;
    }
    // SAFETY: The deck is a live child of the retained array, including after a successful insertion.
    unsafe {
        anki_deck_add_review(
            deck,
            change.day,
            change.new_delta,
            change.review_delta,
            change.milliseconds,
            change.mtime,
        )
    }
    .then_some(())
}
pub(super) fn deck_deltas(p: &Pending, id: i64, change: ReviewDelta) -> Option<()> {
    let stmt =
        // SAFETY: The pending database stays open while this statement binds a copied deck ID.
        unsafe { Statement::prepare(p.db, c"select name from decks where id=?", Some(id)) }.ok()?;
    match stmt.step() {
        101 => return Some(()),
        100 => (),
        _ => return None,
    }
    // SAFETY: The active row projects only the name column.
    let name = unsafe { sqlite3_column_text(stmt.0, 0) };
    if name.is_null() {
        return None;
    }
    // SAFETY: SQLite returned a terminated name and stmt is neither advanced nor finalized during traversal.
    let name = unsafe { CStr::from_ptr(name) }.to_bytes();
    // The SELECT statement stays alive while parent lookups run; its name
    // buffer is stable until that statement is stepped or finalized.
    add_deck_delta(p, id, change)?;
    let mut prefix = name;
    while let Some(separator) = prefix.iter().rposition(|&b| b == 31) {
        prefix = &prefix[..separator];
        apply_parent(p, prefix, change)?;
    }
    Some(())
}
