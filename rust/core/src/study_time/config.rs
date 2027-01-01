use super::{
    CStr, SQLITE_DONE, SQLITE_OK, SQLITE_ROW, Statement, c_void, sqlite3_bind_text,
    sqlite3_column_text,
};

pub(super) unsafe fn config_integer(db: *mut c_void, key: &CStr) -> Result<Option<i32>, ()> {
    let statement =
        // SAFETY: The caller retains the connection through the query and finalization.
        unsafe { Statement::prepare(db, c"select cast(val as text) from config where key=?") }
            .ok_or(())?;
    // SAFETY: The single parameter borrows key until this local statement is finalized before returning.
    if unsafe { sqlite3_bind_text(statement.0, 1, key.as_ptr(), -1, None) } != SQLITE_OK {
        return Err(());
    }
    match statement.step() {
        SQLITE_DONE => Ok(None),
        SQLITE_ROW => {
            // SAFETY: A row from this one-column query is active until the statement is dropped.
            let text = unsafe { sqlite3_column_text(statement.0, 0) };
            if text.is_null() {
                return Err(());
            }
            // SAFETY: SQLite returned non-null terminated text and no subsequent step occurs while parsing it.
            let value = unsafe { CStr::from_ptr(text) }
                .to_str()
                .map_err(|_| ())?
                .trim_start_matches(|c: char| c.is_ascii_whitespace())
                .parse::<i32>()
                .map_err(|_| ())?;
            if !(-2000..=2000).contains(&value) {
                return Err(());
            }
            Ok(Some(value))
        }
        _ => Err(()),
    }
}
