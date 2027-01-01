use super::{CStr, DeckConfig, c_char, c_int, c_void, fields, id, settings, slice};
use core::ptr;

unsafe extern "C" {
    fn sqlite3_prepare_v2(
        db: *mut c_void,
        sql: *const c_char,
        length: c_int,
        stmt: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_bind_int64(stmt: *mut c_void, index: c_int, value: i64) -> c_int;
    fn sqlite3_step(stmt: *mut c_void) -> c_int;
    fn sqlite3_column_blob(stmt: *mut c_void, column: c_int) -> *const c_void;
    fn sqlite3_column_bytes(stmt: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_text(stmt: *mut c_void, column: c_int) -> *const c_char;
    fn sqlite3_finalize(stmt: *mut c_void) -> c_int;
}
pub(crate) struct Statement(pub(crate) *mut c_void);
impl Statement {
    /// # Safety
    /// Keep db open through finalization. The statement must not be stepped
    /// while SQLite-owned column data is borrowed.
    pub(crate) unsafe fn prepare(
        db: *mut c_void,
        sql: &CStr,
        id: Option<i64>,
    ) -> Result<Self, c_int> {
        let mut raw = ptr::null_mut();
        let mut status =
            // SAFETY: the caller keeps db open and sql is terminated. raw receives the sole statement handle.
            unsafe { sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut raw, ptr::null_mut()) };
        if status == 0 && raw.is_null() {
            // SQLite accepts empty SQL without producing a runnable statement.
            return Err(21);
        }
        let statement = Self(raw);
        if status == 0
            && let Some(id) = id
        {
            // SAFETY: the non-null statement takes an integer copy. SQLite rejects invalid parameter indices.
            status = unsafe { sqlite3_bind_int64(raw, 1, id) };
        }
        if status == 0 {
            Ok(statement)
        } else {
            Err(status)
        }
    }
    pub(crate) fn step(&self) -> c_int {
        // SAFETY: successful prepare produced a non-null statement held by this owner until drop.
        unsafe { sqlite3_step(self.0) }
    }
    /// # Safety
    /// Call only on a current SQLITE_ROW and a column in its projection.
    pub(crate) unsafe fn blob(&mut self, column: c_int) -> &[u8] {
        // SAFETY: the caller selected a valid row column. Obtain its blob
        // representation before asking SQLite for the matching byte count.
        let (data, length) = unsafe {
            (
                sqlite3_column_blob(self.0, column),
                sqlite3_column_bytes(self.0, column),
            )
        };
        if data.is_null() || length <= 0 {
            &[]
        } else {
            // SAFETY: SQLite supplies length bytes and the exclusive statement borrow prevents a step or conversion.
            unsafe { slice::from_raw_parts(data.cast(), length as usize) }
        }
    }
}
impl Drop for Statement {
    fn drop(&mut self) {
        // SAFETY: this owner releases the prepared statement once. SQLite permits null on prepare failure.
        unsafe { sqlite3_finalize(self.0) };
    }
}
unsafe fn read_common(db: *mut c_void, deck_id: i64, config: &mut DeckConfig) -> Result<(), c_int> {
    // SAFETY: the open database outlives this local statement. Its single placeholder takes deck_id.
    let mut statement = unsafe {
        Statement::prepare(
            db,
            c"select kind,common from decks where id=?",
            Some(deck_id),
        )
    }?;
    match statement.step() {
        100 => (),
        101 => return Err(12),
        other => return Err(other),
    }
    // SAFETY: step yielded a row projecting kind first. Decode it before reading common.
    config.config_id = id(unsafe { statement.blob(0) }).ok_or(20)?;
    // SAFETY: common is column one in that same row. The parser consumes it before statement drop.
    fields(unsafe { statement.blob(1) }, |f| {
        if f.wire == 0 {
            match f.field {
                3 => config.last_day_studied = f.integer as u32,
                4 => config.new_studied = f.integer as u32,
                5 => config.review_studied = f.integer as u32,
                7 => config.milliseconds_studied = f.integer as u32,
                _ => (),
            }
        }
        Some(())
    })
    .ok_or(20)?;
    drop(statement);
    Ok(())
}
unsafe fn read(db: *mut c_void, deck_id: i64, config: &mut DeckConfig) -> Result<(), c_int> {
    // SAFETY: the caller lends the open connection and an initialized exclusive configuration.
    unsafe { read_common(db, deck_id, config) }?;
    // SAFETY: the deck config query borrows the open connection and binds a copied numeric id.
    let mut statement = unsafe {
        Statement::prepare(
            db,
            c"select config from deck_config where id=?",
            Some(config.config_id),
        )
    }?;
    match statement.step() {
        100 => (),
        101 => return Err(12),
        other => return Err(other),
    }
    // SAFETY: column zero is the config blob in this SQLITE_ROW. settings copies its decoded values.
    settings(unsafe { statement.blob(0) }, config).ok_or(20)?;
    drop(statement);
    // SAFETY: the static FSRS lookup uses no bindings and is finalized before returning to the caller.
    let statement = unsafe {
        Statement::prepare(
            db,
            c"select cast(val as text) from config where key='fsrs'",
            None,
        )
    }?;
    match statement.step() {
        100 => {
            // SAFETY: the row contains one column explicitly converted to text.
            let text = unsafe { sqlite3_column_text(statement.0, 0) };
            config.scheduler.fsrs_enabled =
                // SAFETY: the non-null UTF-8 result remains terminated until step, conversion or finalization.
                !text.is_null() && unsafe { CStr::from_ptr(text) } == c"true";
        }
        101 => config.scheduler.fsrs_enabled = false,
        other => return Err(other),
    }
    Ok(())
}
/// # Safety
/// Database is an open SQLite connection and output is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_deck_config_read(
    db: *mut c_void,
    deck_id: i64,
    output: *mut DeckConfig,
) -> c_int {
    if db.is_null() || output.is_null() {
        return 21;
    }
    // SAFETY: the caller supplies an aligned exclusive slot, initialized before borrowing its fields.
    unsafe {
        output.write(DeckConfig::default());
    }
    // SAFETY: the output is now initialized and all queries finish during the borrowed connection lifetime.
    match unsafe { read(db, deck_id, &mut *output) } {
        Ok(()) => 0,
        Err(code) => code,
    }
}
