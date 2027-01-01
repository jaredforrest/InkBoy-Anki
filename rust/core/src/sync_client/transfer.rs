use super::{
    BATCH, CStr, Client, Entries, Json, Pending, RawJson, Statement, array_empty, borrowed, c_int,
    cJSON_CreateBool, cJSON_GetStringValue, cJSON_IsNull, duplicate, get, item, meta, no_chunks,
    number, parse, replace_array, replace_object, request, sqlite3_column_int64, string, truth,
};

fn append_rows(
    chunk: RawJson,
    (key, index): (&CStr, c_int),
    iter: &mut core::iter::Peekable<Entries>,
    usn: i64,
    rows: &mut usize,
) -> Option<()> {
    while *rows < BATCH {
        let Some(row) = iter.next() else {
            break;
        };
        let copy = duplicate(row)?;
        replace_array(copy.0, index, usn)?;
        borrowed(get(chunk, key)).push(copy)?;
        *rows += 1;
    }
    Some(())
}
fn send_chunks(client: &Client, p: &Pending, usn: i64) -> Option<()> {
    // SAFETY: Pending owns these independent lists and append_rows changes only copies of their rows.
    let (mut cards, mut logs, mut notes) = unsafe {
        (
            Entries::new(p.cards.as_ref()?.0).peekable(),
            Entries::new(p.logs.as_ref()?.0).peekable(),
            Entries::new(p.notes.as_ref()?.0).peekable(),
        )
    };
    while cards.peek().is_some() || logs.peek().is_some() || notes.peek().is_some() {
        let payload =
            parse(c"{\"chunk\":{\"cards\":[],\"revlog\":[],\"notes\":[],\"done\":false}}")?;
        let chunk = payload.get(c"chunk");
        let mut rows = 0;
        for (iter, key, index) in [
            (&mut cards, c"cards", 5),
            (&mut logs, c"revlog", 2),
            (&mut notes, c"notes", 4),
        ] {
            append_rows(chunk, (key, index), iter, usn, &mut rows)?;
        }
        if cards.peek().is_none() && logs.peek().is_none() && notes.peek().is_none() {
            // SAFETY: A successful boolean allocation is adopted by Json and transferred into the chunk.
            replace_object(chunk, c"done", Json::new(unsafe { cJSON_CreateBool(1) })?)?;
        }
        send_chunk(client, &payload)?;
    }
    Some(())
}
fn send_chunk(client: &Client, payload: &Json) -> Option<()> {
    let reply = request(client, c"applyChunk", Some(payload))?;
    // SAFETY: The parsed reply remains owned through this type check.
    if unsafe { cJSON_IsNull(reply.0) } == 0 {
        return None;
    }
    Some(())
}
fn apply_changes(client: &Client, p: &Pending, usn: i64) -> Option<()> {
    let payload = parse(c"{\"changes\":{\"models\":[],\"decks\":[[],[]],\"tags\":[]}}")?;
    let changes = payload.get(c"changes");
    let decks = item(get(changes, c"decks"), 0);
    // SAFETY: The retained deck list remains linked while replacing fields inside its child objects.
    for deck in unsafe { Entries::new(p.decks.as_ref()?.0) } {
        replace_object(deck, c"usn", Json::number(usn as f64)?)?;
        borrowed(decks).push(duplicate(deck)?)?;
    }
    if !array_empty(p.notes.as_ref()?.0) {
        borrowed(get(changes, c"tags")).push(string(c"leech".as_ptr())?)?;
    }
    check_response(client, &payload)
}
fn check_response(client: &Client, payload: &Json) -> Option<()> {
    let reply = request(client, c"applyChanges", Some(payload))?;
    let decks = reply.get(c"decks");
    if !array_empty(reply.get(c"models"))
        || !array_empty(reply.get(c"tags"))
        || !array_empty(item(decks, 0))
        || !array_empty(item(decks, 1))
    {
        return None;
    }
    loop {
        let reply = request(client, c"chunk", None)?;
        if !no_chunks(reply.0) {
            return None;
        }
        if truth(reply.get(c"done")) {
            break;
        }
    }
    Some(())
}
fn finish(client: &Client, p: &Pending) -> Option<u32> {
    let payload = parse(c"{\"client\":[[0,0,0]]}")?;
    let counts = borrowed(payload.get(c"client"));
    for (i, sql) in [
        c"select count(*) from cards not indexed",
        c"select count(*) from notes not indexed",
        c"select count(*) from revlog not indexed",
        c"select count(*) from graves not indexed",
        c"select count(*) from notetypes not indexed",
        c"select count(*) from decks not indexed",
        c"select count(*) from deck_config not indexed",
    ]
    .into_iter()
    .enumerate()
    {
        // SAFETY: The open snapshot outlives this fixed single-column aggregate query.
        let stmt = unsafe { Statement::prepare(p.db, sql, None) }.ok()?;
        if stmt.step() != 100 {
            return None;
        }
        // SAFETY: Statement stepping returned the aggregate count at column zero.
        let count = unsafe { sqlite3_column_int64(stmt.0, 0) }
            + if i == 2 { i64::from(p.count) } else { 0 };
        counts.push(Json::number(count as f64)?)?;
    }
    let reply = request(client, c"sanityCheck2", Some(&payload))?;
    // SAFETY: The retained reply owns the optional status child through inspection.
    let status = unsafe { cJSON_GetStringValue(reply.get(c"status")) };
    // SAFETY: The non-null cJSON string remains terminated and valid until the reply is dropped.
    if status.is_null() || unsafe { CStr::from_ptr(status) } != c"ok" {
        return None;
    }
    let finish = request(client, c"finish", None)?;
    if number(finish.0)? <= 0 {
        return None;
    }
    Some(p.count)
}
fn start(client: &Client, p: &Pending, started: &mut bool) -> Option<i64> {
    // SAFETY: The pending snapshot is open for this fixed three-column metadata query.
    let stmt = unsafe { Statement::prepare(p.db, c"select mod,scm,usn from col", None) }.ok()?;
    if stmt.step() != 100 {
        return None;
    }
    // SAFETY: The successful metadata query projects all three integer fields in this order.
    let [modification, schema, usn] = unsafe { [0, 1, 2].map(|i| sqlite3_column_int64(stmt.0, i)) };
    drop(stmt);
    let reply = meta(client)?;
    if !truth(reply.get(c"cont"))
        || number(reply.get(c"mod")) != Some(modification)
        || number(reply.get(c"scm")) != Some(schema)
        || number(reply.get(c"usn")) != Some(usn)
    {
        return None;
    }
    let payload = Json::object()?;
    payload.add(c"minUsn", Json::number(usn as f64)?)?;
    // SAFETY: Json adopts the new boolean and transfers it only if insertion succeeds.
    payload.add(c"lnewer", Json::new(unsafe { cJSON_CreateBool(0) })?)?;
    *started = true;
    let reply = request(client, c"start", Some(&payload))?;
    if ![c"cards", c"decks", c"notes"]
        .iter()
        .all(|key| array_empty(reply.get(key)))
    {
        return None;
    }
    Some(usn)
}
pub(super) fn push(client: &Client, p: &Pending, started: &mut bool) -> Option<u32> {
    let usn = start(client, p, started)?;
    apply_changes(client, p, usn)?;
    send_chunks(client, p, usn)?;
    finish(client, p)
}
