use super::{CStr, DeckConfig, c_char, c_int, c_void, fields, id, ptr, settings, slice};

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
    pub(crate) unsafe fn prepare(
        db: *mut c_void,
        sql: &CStr,
        id: Option<i64>,
    ) -> Result<Self, c_int> {
        let mut raw = ptr::null_mut();
        let mut status =
            unsafe { sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut raw, ptr::null_mut()) };
        let statement = Self(raw);
        if status == 0
            && let Some(id) = id
        {
            status = unsafe { sqlite3_bind_int64(raw, 1, id) };
        }
        if status == 0 {
            Ok(statement)
        } else {
            Err(status)
        }
    }
    pub(crate) fn step(&self) -> c_int {
        unsafe { sqlite3_step(self.0) }
    }
    pub(crate) fn blob(&self, column: c_int) -> &[u8] {
        let data = unsafe { sqlite3_column_blob(self.0, column) };
        let length = unsafe { sqlite3_column_bytes(self.0, column) };
        if data.is_null() || length <= 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(data.cast(), length as usize) }
        }
    }
}
impl Drop for Statement {
    fn drop(&mut self) {
        unsafe { sqlite3_finalize(self.0) };
    }
}
unsafe fn read_common(db: *mut c_void, deck_id: i64, config: &mut DeckConfig) -> Result<(), c_int> {
    let statement = unsafe {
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
    config.config_id = id(statement.blob(0)).ok_or(20)?;
    fields(statement.blob(1), |f| {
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
    unsafe { read_common(db, deck_id, config) }?;
    let statement = unsafe {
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
    settings(statement.blob(0), config).ok_or(20)?;
    drop(statement);
    let statement = unsafe {
        Statement::prepare(
            db,
            c"select cast(val as text) from config where key='fsrs'",
            None,
        )
    }?;
    match statement.step() {
        100 => {
            let text = unsafe { sqlite3_column_text(statement.0, 0) };
            config.scheduler.fsrs_enabled =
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
    unsafe {
        output.write(DeckConfig::default());
    }
    match unsafe { read(db, deck_id, &mut *output) } {
        Ok(()) => 0,
        Err(code) => code,
    }
}
