//! Direct Anki synchronization with bounded downloads and durable review deduplication.
use crate::{
    collection::{Card, anki_card_clear, anki_collection_card, anki_collection_open},
    deck_config::Statement,
    deck_wire::{anki_deck_add_review, anki_deck_wire},
    journal::{self, State},
    review_record::{
        Json, RawJson, cJSON_GetArraySize, cJSON_GetStringValue, cJSON_IsArray, cJSON_IsObject,
        cJSON_Parse, cJSON_PrintUnformatted, cJSON_free,
    },
    study_session::{Entries, get, integer, item, number},
    sync_wire::{Transport, anki_wire_request},
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    mem::{ManuallyDrop, MaybeUninit},
    ptr,
};

const JSON_LIMIT: usize = 1024 * 1024;
const DATABASE_LIMIT: usize = 128 * 1024 * 1024;
const BATCH: usize = 100;
const MAX_REVIEWS: u32 = 256;
#[cfg(all(not(target_arch = "xtensa"), target_os = "linux"))]
const CREATE_NEW: c_int = 1 | 64 | 128;
#[cfg(target_os = "macos")]
const CREATE_NEW: c_int = 1 | 0x200 | 0x800;

#[repr(C)]
pub struct Client {
    transport: Transport,
    key: *const c_char,
    session: *const c_char,
}

unsafe extern "C" {
    fn cJSON_ParseWithLength(bytes: *const c_char, length: usize) -> RawJson;
    fn cJSON_ParseWithLengthOpts(
        bytes: *const c_char,
        length: usize,
        end: *mut *const c_char,
        require_null: c_int,
    ) -> RawJson;
    fn cJSON_CreateString(value: *const c_char) -> RawJson;
    fn cJSON_CreateBool(value: c_int) -> RawJson;
    fn cJSON_IsTrue(value: RawJson) -> c_int;
    fn cJSON_IsNull(value: RawJson) -> c_int;
    fn cJSON_Duplicate(value: RawJson, recurse: c_int) -> RawJson;
    fn cJSON_ReplaceItemViaPointer(parent: RawJson, old: RawJson, new: RawJson) -> c_int;
    fn cJSON_ReplaceItemInArray(array: RawJson, index: c_int, item: RawJson) -> c_int;
    fn cJSON_ReplaceItemInObjectCaseSensitive(
        object: RawJson,
        key: *const c_char,
        item: RawJson,
    ) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_column_int64(stmt: *mut c_void, column: c_int) -> i64;
    fn sqlite3_column_text(stmt: *mut c_void, column: c_int) -> *const c_char;
    fn sqlite3_bind_text(
        stmt: *mut c_void,
        index: c_int,
        text: *const c_char,
        length: c_int,
        destructor: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int;
    fn malloc(size: usize) -> *mut c_void;
    fn realloc(memory: *mut c_void, size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
    fn fdopen(fd: c_int, mode: *const c_char) -> *mut c_void;
    fn fwrite(data: *const c_void, size: usize, count: usize, file: *mut c_void) -> usize;
    fn fflush(file: *mut c_void) -> c_int;
    fn fclose(file: *mut c_void) -> c_int;
    fn fsync(fd: c_int) -> c_int;
    #[cfg(not(target_arch = "xtensa"))]
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    #[cfg(target_arch = "xtensa")]
    fn inkboy_open_download(path: *const c_char) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn unlink(path: *const c_char) -> c_int;
    fn rename(from: *const c_char, to: *const c_char) -> c_int;
    fn access(path: *const c_char, mode: c_int) -> c_int;
}

struct Buffer {
    data: *mut u8,
    length: usize,
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            free(self.data.cast());
        }
    }
}
struct Printed(*mut c_char);
impl Printed {
    fn new(json: &Json) -> Option<Self> {
        let raw = unsafe { cJSON_PrintUnformatted(json.0) };
        (!raw.is_null()).then_some(Self(raw))
    }
}
impl Drop for Printed {
    fn drop(&mut self) {
        unsafe {
            cJSON_free(self.0.cast());
        }
    }
}
struct Database(*mut c_void);
impl Database {
    unsafe fn open(path: *const c_char) -> Option<Self> {
        let mut db = ptr::null_mut();
        (unsafe { anki_collection_open(path, &mut db) } == 0).then_some(Self(db))
    }
}
impl Drop for Database {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                sqlite3_close(self.0);
            }
        }
    }
}
fn parse(raw: &CStr) -> Option<Json> {
    Json::new(unsafe { cJSON_Parse(raw.as_ptr()) })
}
fn string(raw: *const c_char) -> Option<Json> {
    if raw.is_null() {
        None
    } else {
        Json::new(unsafe { cJSON_CreateString(raw) })
    }
}
fn duplicate(raw: RawJson) -> Option<Json> {
    Json::new(unsafe { cJSON_Duplicate(raw, 1) })
}
fn array_empty(raw: RawJson) -> bool {
    unsafe { cJSON_IsArray(raw) != 0 && cJSON_GetArraySize(raw) == 0 }
}
fn truth(raw: RawJson) -> bool {
    unsafe { cJSON_IsTrue(raw) != 0 }
}
fn borrowed(raw: RawJson) -> ManuallyDrop<Json> {
    ManuallyDrop::new(Json(raw))
}
fn replace_array(raw: RawJson, index: c_int, value: i64) -> Option<()> {
    let json = Json::number(value as f64)?;
    if unsafe { cJSON_ReplaceItemInArray(raw, index, json.0) } == 0 {
        return None;
    }
    core::mem::forget(json);
    Some(())
}
fn replace_object(raw: RawJson, key: &CStr, json: Json) -> Option<()> {
    if unsafe { cJSON_ReplaceItemInObjectCaseSensitive(raw, key.as_ptr(), json.0) } == 0 {
        return None;
    }
    core::mem::forget(json);
    Some(())
}
fn no_chunks(raw: RawJson) -> bool {
    (unsafe { cJSON_IsObject(raw) != 0 })
        && [c"cards", c"notes", c"revlog"].iter().all(|key| {
            let item = get(raw, key);
            item.is_null() || array_empty(item)
        })
}
fn make_header(client: &Client) -> Option<Printed> {
    let json = Json::object()?;
    json.add(c"v", Json::number(11.)?)?;
    json.add(c"k", string(client.key)?)?;
    json.add(c"s", string(client.session)?)?;
    json.add(c"c", string(c"InkBoy-dev".as_ptr())?)?;
    Printed::new(&json)
}
unsafe extern "C" fn json_sink(context: *mut c_void, data: *const c_void, length: usize) -> bool {
    let buffer = unsafe { &mut *context.cast::<Buffer>() };
    if length > JSON_LIMIT - buffer.length {
        return false;
    }
    let next = unsafe { realloc(buffer.data.cast(), buffer.length + length + 1) }.cast::<u8>();
    if next.is_null() {
        return false;
    }
    unsafe {
        ptr::copy_nonoverlapping(data.cast::<u8>(), next.add(buffer.length), length);
        next.add(buffer.length + length).write(0);
    }
    buffer.data = next;
    buffer.length += length;
    true
}
fn request(client: &Client, method: &CStr, payload: Option<&Json>) -> Option<Json> {
    let header = make_header(client)?;
    let body = match payload {
        Some(payload) => Some(Printed::new(payload)?),
        None => None,
    };
    let json = body.as_ref().map_or(c"{}".as_ptr(), |p| p.0);
    let length = unsafe { CStr::from_ptr(json) }.to_bytes().len();
    let mut response = Buffer {
        data: ptr::null_mut(),
        length: 0,
    };
    if !unsafe {
        anki_wire_request(
            &client.transport,
            method.as_ptr(),
            header.0,
            json,
            length,
            JSON_LIMIT,
            Some(json_sink),
            (&mut response as *mut Buffer).cast(),
        )
    } || response.length == 0
    {
        return None;
    }
    Json::new(unsafe {
        cJSON_ParseWithLengthOpts(
            response.data.cast(),
            response.length + 1,
            ptr::null_mut(),
            1,
        )
    })
}
/// # Safety
/// Client, method and optional payload must be valid for the request.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_sync_json(
    client: *mut Client,
    method: *const c_char,
    payload: RawJson,
) -> RawJson {
    if client.is_null() || method.is_null() {
        return ptr::null_mut();
    }
    let payload = borrowed(payload);
    request(
        unsafe { &*client },
        unsafe { CStr::from_ptr(method) },
        (!payload.0.is_null()).then_some(&*payload),
    )
    .map_or(ptr::null_mut(), Json::into_raw)
}
unsafe extern "C" fn file_sink(file: *mut c_void, data: *const c_void, length: usize) -> bool {
    unsafe { fwrite(data, 1, length, file) == length }
}
fn snapshot_valid(path: *const c_char) -> bool {
    let Some(db) = (unsafe { Database::open(path) }) else {
        return false;
    };
    let valid_metadata = unsafe { Statement::prepare(db.0, c"select mod,scm,usn from col", None) }
        .is_ok_and(|stmt| stmt.step() == 100);
    if !valid_metadata {
        return false;
    }
    // Validate the critical tables without registering a substitute for
    // Anki's Unicode collation. SQLite requires that custom collation to
    // check some secondary indexes, which this read-only client never uses.
    for sql in [
        c"pragma quick_check(cards)",
        c"pragma quick_check(notes)",
        c"pragma quick_check(revlog)",
        c"pragma quick_check(col)",
        c"pragma quick_check(graves)",
        c"pragma quick_check(deck_config)",
    ] {
        let Ok(stmt) = (unsafe { Statement::prepare(db.0, sql, None) }) else {
            return false;
        };
        if stmt.step() != 100 {
            return false;
        }
        let text = unsafe { sqlite3_column_text(stmt.0, 0) };
        if text.is_null() || unsafe { CStr::from_ptr(text) } != c"ok" || stmt.step() != 101 {
            return false;
        }
    }
    for sql in [
        c"select id,nid,did from cards limit 1",
        c"select id,flds from notes limit 1",
        c"select id,name,kind,common from decks not indexed",
        c"select id,name,config from notetypes not indexed",
        c"select id,config from deck_config not indexed",
        c"select ntid,ord,name,config from fields not indexed",
        c"select ntid,ord,name,config from templates not indexed",
        c"select id from revlog limit 1",
        c"select oid from graves limit 1",
    ] {
        let Ok(stmt) = (unsafe { Statement::prepare(db.0, sql, None) }) else {
            return false;
        };
        loop {
            match stmt.step() {
                100 => (),
                101 => break,
                _ => return false,
            }
        }
    }
    true
}
/// # Safety
/// Client must be valid and new_path a valid C string; the destination must be absent.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_sync_download(client: *mut Client, new_path: *const c_char) -> bool {
    let Some(client) = (unsafe { client.as_ref() }) else {
        return false;
    };
    if new_path.is_null() {
        return false;
    }
    let Some(header) = make_header(client) else {
        return false;
    };
    #[cfg(target_arch = "xtensa")]
    let fd = unsafe { inkboy_open_download(new_path) };
    #[cfg(not(target_arch = "xtensa"))]
    let fd = unsafe { open(new_path, CREATE_NEW, 0o600 as c_int) };
    if fd < 0 {
        return false;
    }
    let file = unsafe { fdopen(fd, c"wb".as_ptr()) };
    let mut ok = false;
    if !file.is_null() {
        ok = unsafe {
            anki_wire_request(
                &client.transport,
                c"download".as_ptr(),
                header.0,
                c"{}".as_ptr(),
                2,
                DATABASE_LIMIT,
                Some(file_sink),
                file,
            ) && fflush(file) == 0
                && fsync(fd) == 0
        };
        if unsafe { fclose(file) } != 0 {
            ok = false;
        }
    } else {
        unsafe {
            close(fd);
        }
    }
    if ok {
        ok = snapshot_valid(new_path);
    }
    if !ok {
        unsafe {
            unlink(new_path);
        }
    }
    ok
}
fn log_status(db: *mut c_void, row: RawJson) -> i32 {
    if unsafe { cJSON_IsArray(row) } == 0 || unsafe { cJSON_GetArraySize(row) } != 9 {
        return -1;
    }
    let mut values = [0; 9];
    for (i, value) in values.iter_mut().enumerate() {
        let Some(n) = integer(row, i as c_int) else {
            return -1;
        };
        *value = n;
    }
    let Ok(stmt) =
        (unsafe { Statement::prepare(db, c"select * from revlog where id=?", Some(values[0])) })
    else {
        return -1;
    };
    match stmt.step() {
        101 => 0,
        100 if values.iter().enumerate().all(|(i, &value)| {
            i == 2 || unsafe { sqlite3_column_int64(stmt.0, i as c_int) } == value
        }) =>
        {
            1
        }
        _ => -1,
    }
}
struct Pending {
    db: *mut c_void,
    cards: Option<Json>,
    logs: Option<Json>,
    decks: Option<Json>,
    notes: Option<Json>,
    count: u32,
    confirm_only: bool,
}
impl Pending {
    fn new(db: *mut c_void, confirm_only: bool) -> Option<Self> {
        let mut p = Self {
            db,
            cards: None,
            logs: None,
            decks: None,
            notes: None,
            count: 0,
            confirm_only,
        };
        if !confirm_only {
            p.cards = Some(Json::array()?);
            p.logs = Some(Json::array()?);
            p.decks = Some(Json::array()?);
            p.notes = Some(Json::array()?);
        }
        Some(p)
    }
}
fn find_row(rows: RawJson, id: i64, deck: bool) -> RawJson {
    unsafe { Entries::new(rows) }
        .find(|&row| {
            if deck {
                number(get(row, c"id")) == Some(id)
            } else {
                integer(row, 0) == Some(id)
            }
        })
        .unwrap_or(ptr::null_mut())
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
fn deck_deltas(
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
fn add_leech_note(p: &Pending, note_id: i64, stamp: i64) -> Option<()> {
    let notes = p.notes.as_ref()?;
    if !find_row(notes.0, note_id, false).is_null() {
        return Some(());
    }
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
    let tags = unsafe { sqlite3_column_text(stmt.0, 3) };
    let guid = unsafe { sqlite3_column_text(stmt.0, 0) };
    let fields = unsafe { sqlite3_column_text(stmt.0, 4) };
    if tags.is_null() || guid.is_null() || fields.is_null() {
        return None;
    }
    let tags = unsafe { CStr::from_ptr(tags) }.to_bytes();
    if tags
        .split(|&b| b == b' ')
        .any(|tag| tag.eq_ignore_ascii_case(b"leech"))
    {
        return Some(());
    }
    let size = tags.len().checked_add(9)?;
    let updated = unsafe { malloc(size) }.cast::<u8>();
    if updated.is_null() {
        return None;
    }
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
    let note = Json::array()?;
    for value in [
        Json::number(note_id as f64)?,
        string(guid)?,
        Json::number(unsafe { sqlite3_column_int64(stmt.0, 1) } as f64)?,
        Json::number(stamp.max(unsafe { sqlite3_column_int64(stmt.0, 2) }) as f64)?,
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
    notes.push(note)
}
fn collect(p: &mut Pending, data: *const c_void, length: usize) -> Option<()> {
    let record = Json::new(unsafe { cJSON_ParseWithLength(data.cast(), length) })?;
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
    let card = record.get(c"card");
    if unsafe { cJSON_IsArray(card) } == 0 || unsafe { cJSON_GetArraySize(card) } != 18 {
        return None;
    }
    let card_id = integer(card, 0)?;
    let note_id = integer(card, 1)?;
    if card_id != integer(log, 1)? {
        return None;
    }
    let log_id = integer(log, 0)?;
    let deck_id = integer(card, 2)?;
    let stamp = integer(card, 4)?;
    let reps = integer(card, 11)?;
    let day = u32::try_from(number(record.get(c"day"))?).ok()?;
    let new_delta = u32::try_from(number(record.get(c"new"))?).ok()?;
    let review_delta = u32::try_from(number(record.get(c"review"))?).ok()?;
    let duration = u32::try_from(integer(log, 7)?).ok()?;
    let logs = p.logs.as_ref()?;
    let cards = p.cards.as_ref()?;
    if new_delta > 1 || review_delta > 1 || !find_row(logs.0, log_id, false).is_null() {
        return None;
    }
    let mut current = MaybeUninit::<Card>::uninit();
    let status = unsafe { anki_collection_card(p.db, card_id, current.as_mut_ptr()) };
    if status != 0 && status != 12 {
        return None;
    }
    let update = if status == 0 {
        let mut current = unsafe { current.assume_init() };
        let update = current.deck_id == deck_id
            && (current.modified < stamp
                || (current.modified == stamp && i64::from(current.reps) < reps));
        unsafe {
            anki_card_clear(&mut current);
        }
        update
    } else {
        false
    };
    if update {
        let previous = find_row(cards.0, card_id, false);
        let copy = duplicate(card)?;
        if previous.is_null() {
            cards.push(copy)?;
        } else {
            let previous_mod = integer(previous, 4)?;
            let previous_reps = integer(previous, 11)?;
            if stamp > previous_mod || (stamp == previous_mod && reps > previous_reps) {
                if unsafe { cJSON_ReplaceItemViaPointer(cards.0, previous, copy.0) } == 0 {
                    return None;
                }
                core::mem::forget(copy);
            }
        }
    }
    logs.push(duplicate(log)?)?;
    deck_deltas(p, deck_id, day, new_delta, review_delta, duration, stamp)?;
    if truth(record.get(c"leech")) {
        add_leech_note(p, note_id, stamp)?;
    }
    p.count += 1;
    Some(())
}
unsafe extern "C" fn collect_record(
    context: *mut c_void,
    data: *const c_void,
    length: usize,
) -> bool {
    collect(unsafe { &mut *context.cast::<Pending>() }, data, length).is_some()
}
fn scan(p: &mut Pending, journal_path: *const c_char) -> bool {
    let mut valid = 0;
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
    let Some(db) = (unsafe { Database::open(snapshot) }) else {
        return false;
    };
    let Some(mut p) = Pending::new(db.0, true) else {
        return false;
    };
    scan(&mut p, journal)
}
fn meta(client: &Client) -> Option<Json> {
    request(
        client,
        c"meta",
        Some(&parse(
            c"{\"v\":11,\"cv\":\"anki,26.11 (InkBoy-dev),linux\"}",
        )?),
    )
}
fn push(client: &Client, p: &Pending, started: &mut bool) -> Option<u32> {
    let stmt = unsafe { Statement::prepare(p.db, c"select mod,scm,usn from col", None) }.ok()?;
    if stmt.step() != 100 {
        return None;
    }
    let modification = unsafe { sqlite3_column_int64(stmt.0, 0) };
    let schema = unsafe { sqlite3_column_int64(stmt.0, 1) };
    let usn = unsafe { sqlite3_column_int64(stmt.0, 2) };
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
    payload.add(c"lnewer", Json::new(unsafe { cJSON_CreateBool(0) })?)?;
    *started = true;
    let reply = request(client, c"start", Some(&payload))?;
    if ![c"cards", c"decks", c"notes"]
        .iter()
        .all(|key| array_empty(reply.get(key)))
    {
        return None;
    }
    let payload = parse(c"{\"changes\":{\"models\":[],\"decks\":[[],[]],\"tags\":[]}}")?;
    let changes = payload.get(c"changes");
    let decks = item(get(changes, c"decks"), 0);
    for deck in unsafe { Entries::new(p.decks.as_ref()?.0) } {
        replace_object(deck, c"usn", Json::number(usn as f64)?)?;
        borrowed(decks).push(duplicate(deck)?)?;
    }
    if !array_empty(p.notes.as_ref()?.0) {
        borrowed(get(changes, c"tags")).push(string(c"leech".as_ptr())?)?;
    }
    let reply = request(client, c"applyChanges", Some(&payload))?;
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
    let mut cards = unsafe { Entries::new(p.cards.as_ref()?.0) }.peekable();
    let mut logs = unsafe { Entries::new(p.logs.as_ref()?.0) }.peekable();
    let mut notes = unsafe { Entries::new(p.notes.as_ref()?.0) }.peekable();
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
            while rows < BATCH {
                let Some(row) = iter.next() else {
                    break;
                };
                let copy = duplicate(row)?;
                replace_array(copy.0, index, usn)?;
                borrowed(get(chunk, key)).push(copy)?;
                rows += 1;
            }
        }
        if cards.peek().is_none() && logs.peek().is_none() && notes.peek().is_none() {
            replace_object(chunk, c"done", Json::new(unsafe { cJSON_CreateBool(1) })?)?;
        }
        let reply = request(client, c"applyChunk", Some(&payload))?;
        if unsafe { cJSON_IsNull(reply.0) } == 0 {
            return None;
        }
    }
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
        let stmt = unsafe { Statement::prepare(p.db, sql, None) }.ok()?;
        if stmt.step() != 100 {
            return None;
        }
        let count = unsafe { sqlite3_column_int64(stmt.0, 0) }
            + if i == 2 { i64::from(p.count) } else { 0 };
        counts.push(Json::number(count as f64)?)?;
    }
    let reply = request(client, c"sanityCheck2", Some(&payload))?;
    let status = unsafe { cJSON_GetStringValue(reply.get(c"status")) };
    if status.is_null() || unsafe { CStr::from_ptr(status) } != c"ok" {
        return None;
    }
    let finish = request(client, c"finish", None)?;
    if number(finish.0)? <= 0 {
        return None;
    }
    Some(p.count)
}
/// # Safety
/// Client must be valid, paths must be C strings and uploaded writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_sync_push(
    client: *mut Client,
    snapshot: *const c_char,
    journal: *const c_char,
    uploaded: *mut u32,
) -> bool {
    let Some(client) = (unsafe { client.as_ref() }) else {
        return false;
    };
    if snapshot.is_null() || journal.is_null() || uploaded.is_null() {
        return false;
    }
    unsafe {
        uploaded.write(0);
    }
    let Some(db) = (unsafe { Database::open(snapshot) }) else {
        return false;
    };
    let Some(mut p) = Pending::new(db.0, false) else {
        return false;
    };
    if !scan(&mut p, journal) {
        return false;
    }
    if p.count == 0 {
        return true;
    }
    let mut started = false;
    if let Some(count) = push(client, &p, &mut started) {
        unsafe {
            uploaded.write(count);
        }
        true
    } else {
        if started {
            request(client, c"abort", None);
        }
        false
    }
}
/// # Safety
/// Paths must be valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_sync_recover_snapshot(
    snapshot: *const c_char,
    backup: *const c_char,
) -> bool {
    if snapshot.is_null() || backup.is_null() {
        return false;
    }
    if snapshot_valid(snapshot) {
        return true;
    }
    if !snapshot_valid(backup) {
        return false;
    }
    // Once a valid backup is established, the corrupt file can be removed.
    // A reset between removal and rename leaves the valid backup available.
    remove(snapshot) && unsafe { rename(backup, snapshot) == 0 }
}
fn remove(path: *const c_char) -> bool {
    (unsafe { unlink(path) == 0 }) || journal::errno() == 2
}
/// # Safety
/// Client must be valid, all paths distinct valid C strings, uploaded writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_sync_refresh(
    client: *mut Client,
    snapshot: *const c_char,
    journal: *const c_char,
    temporary: *const c_char,
    backup: *const c_char,
    uploaded: *mut u32,
) -> bool {
    if client.is_null() || uploaded.is_null() {
        return false;
    }
    let paths = [snapshot, journal, temporary, backup];
    if paths.iter().any(|p| p.is_null()) {
        return false;
    }
    for i in 0..paths.len() {
        for j in i + 1..paths.len() {
            if unsafe { CStr::from_ptr(paths[i]) == CStr::from_ptr(paths[j]) } {
                return false;
            }
        }
    }
    unsafe {
        uploaded.write(0);
    }
    if unsafe { journal::anki_journal_recover_tail(journal) } != State::Ok {
        return false;
    }
    // Try the local recovery first. If neither copy is usable, downloading
    // a fresh server snapshot remains possible, including with a pending journal.
    let snapshot_ok = if unsafe { access(backup, 0) } == 0 {
        unsafe { anki_sync_recover_snapshot(snapshot, backup) }
    } else {
        snapshot_valid(snapshot)
    };
    let Some(meta) = meta(unsafe { &*client }) else {
        return false;
    };
    if !truth(meta.get(c"cont")) {
        return false;
    }
    let (Some(remote_mod), Some(remote_schema), Some(remote_usn)) = (
        number(meta.get(c"mod")),
        number(meta.get(c"scm")),
        number(meta.get(c"usn")),
    ) else {
        return false;
    };
    let unchanged = snapshot_ok
        && if let Some(db) = unsafe { Database::open(snapshot) } {
            unsafe { Statement::prepare(db.0, c"select mod,scm,usn from col", None) }.is_ok_and(
                |stmt| {
                    stmt.step() == 100
                        && unsafe { sqlite3_column_int64(stmt.0, 0) } == remote_mod
                        && unsafe { sqlite3_column_int64(stmt.0, 1) } == remote_schema
                        && unsafe { sqlite3_column_int64(stmt.0, 2) } == remote_usn
                },
            )
        } else {
            false
        };
    if unchanged {
        if unsafe { anki_sync_confirm(snapshot, journal) } {
            return remove(journal);
        }
        // The server and our local base are identical. Upload local reviews
        // incrementally against this base, avoiding an unnecessary full download.
        // push rechecks remote metadata and the journal before starting.
        let mut count = 0;
        if !unsafe { anki_sync_push(client, snapshot, journal, &mut count) } || count == 0 {
            return false;
        }
        unsafe {
            *uploaded += count;
        }
    }
    let mut confirmed = false;
    for _ in 0..256 {
        if !remove(temporary) || !unsafe { anki_sync_download(client, temporary) } {
            return false;
        }
        if unsafe { anki_sync_confirm(temporary, journal) } {
            confirmed = true;
            break;
        }
        let mut count = 0;
        if !unsafe { anki_sync_push(client, temporary, journal, &mut count) } || count == 0 {
            return false;
        }
        unsafe {
            *uploaded += count;
        }
    }
    if !confirmed {
        return false;
    }
    if snapshot_ok {
        if !remove(backup) || unsafe { rename(snapshot, backup) } != 0 {
            return false;
        }
    } else if !remove(snapshot) {
        // Preserve any recovery copy when the old current snapshot is damaged.
        return false;
    }
    if unsafe { rename(temporary, snapshot) } != 0 {
        unsafe {
            anki_sync_recover_snapshot(snapshot, backup);
        }
        return false;
    }
    // Never clear the journal before validating the newly published snapshot.
    (unsafe { anki_sync_confirm(snapshot, journal) }) && remove(journal)
}
