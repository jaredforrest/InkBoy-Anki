use super::{
    CStr, Json, Pending, Statement, anki_deck_add_review, anki_deck_wire, c_int, find_row,
    sqlite3_bind_text, sqlite3_column_int64, sqlite3_column_text,
};

fn lookup_parent(p: &Pending, prefix: &[u8]) -> Option<Statement> {
    let parent = unsafe {
        Statement::prepare(
            p.db,
            c"select id from decks where name=? collate binary",
            None,
        )
    }
    .ok()?;
    if unsafe {
        sqlite3_bind_text(
            parent.0,
            1,
            prefix.as_ptr().cast(),
            prefix.len() as c_int,
            None,
        )
    } != 0
    {
        return None;
    }
    Some(parent)
}
fn add_deck_delta(
    p: &Pending,
    id: i64,
    day: u32,
    new_delta: u32,
    review_delta: u32,
    duration: u32,
    stamp: i64,
) -> Option<()> {
    let decks = p.decks.as_ref()?;
    let mut deck = find_row(decks.0, id, true);
    if deck.is_null() {
        let json = Json::new(unsafe { anki_deck_wire(p.db, id) })?;
        deck = json.0;
        decks.push(json)?;
    }
    unsafe { anki_deck_add_review(deck, day, new_delta, review_delta, duration, stamp) }
        .then_some(())
}
pub(super) fn deck_deltas(
    p: &Pending,
    id: i64,
    day: u32,
    new_delta: u32,
    review_delta: u32,
    duration: u32,
    stamp: i64,
) -> Option<()> {
    let stmt =
        unsafe { Statement::prepare(p.db, c"select name from decks where id=?", Some(id)) }.ok()?;
    match stmt.step() {
        101 => return Some(()),
        100 => (),
        _ => return None,
    }
    let name = unsafe { sqlite3_column_text(stmt.0, 0) };
    if name.is_null() {
        return None;
    }
    let name = unsafe { CStr::from_ptr(name) }.to_bytes();
    // The SELECT statement stays alive while parent lookups run; its name
    // buffer is stable until that statement is stepped or finalized.
    add_deck_delta(p, id, day, new_delta, review_delta, duration, stamp)?;
    let mut prefix = name;
    while let Some(separator) = prefix.iter().rposition(|&b| b == 31) {
        prefix = &prefix[..separator];
        let parent = lookup_parent(p, prefix)?;
        match parent.step() {
            100 => add_deck_delta(
                p,
                unsafe { sqlite3_column_int64(parent.0, 0) },
                day,
                new_delta,
                review_delta,
                duration,
                stamp,
            )?,
            101 => (),
            _ => return None,
        }
    }
    Some(())
}
