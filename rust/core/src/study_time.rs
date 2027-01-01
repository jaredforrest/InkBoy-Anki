//! Compute Anki's study-day rollover from the collection settings.
use crate::scheduler::Time;
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
};

const DAY: i64 = 86400;
const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_DONE: c_int = 101;

unsafe extern "C" {
    fn sqlite3_prepare_v2(
        db: *mut c_void,
        sql: *const c_char,
        length: c_int,
        statement: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_bind_text(
        statement: *mut c_void,
        parameter: c_int,
        text: *const c_char,
        length: c_int,
        destructor: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int;
    fn sqlite3_step(statement: *mut c_void) -> c_int;
    fn sqlite3_column_int64(statement: *mut c_void, column: c_int) -> i64;
    fn sqlite3_column_text(statement: *mut c_void, column: c_int) -> *const c_char;
    fn sqlite3_finalize(statement: *mut c_void) -> c_int;
}

struct Statement(*mut c_void);

impl Statement {
    unsafe fn prepare(db: *mut c_void, query: &CStr) -> Option<Self> {
        let mut raw = ptr::null_mut();
        let status =
            // SAFETY: The caller retains the open connection and the terminated SQL is compiled into a local slot.
            unsafe { sqlite3_prepare_v2(db, query.as_ptr(), -1, &mut raw, ptr::null_mut()) };
        let statement = Self(raw);
        if status == SQLITE_OK && !raw.is_null() {
            Some(statement)
        } else {
            None
        }
    }
    fn step(&self) -> c_int {
        // SAFETY: This owned statement is live and no borrowed SQLite column survives a step.
        unsafe { sqlite3_step(self.0) }
    }
}

impl Drop for Statement {
    fn drop(&mut self) {
        // SAFETY: This guard owns the sole statement handle and finalize also accepts null on failure.
        unsafe { sqlite3_finalize(self.0) };
    }
}

mod config;
use config::config_integer;

/// Day boundary settings persisted alongside a collection.
pub struct CollectionClock {
    pub creation: i64,
    pub rollover: Option<i32>,
    pub creation_offset: Option<i32>,
}

pub fn study_time(
    CollectionClock {
        creation,
        rollover,
        creation_offset,
    }: CollectionClock,
    now: i64,
    offset_minutes_west: i32,
    last_review: i64,
) -> Option<Time> {
    if !(1577836800..=4102444800).contains(&now)
        || !(-1380..=1380).contains(&offset_minutes_west)
        || creation <= 0
        || creation > now
        || !(0..=23).contains(&rollover.unwrap_or(4))
    {
        return None;
    }
    let offset = i64::from(offset_minutes_west) * 60;
    let local = now - offset;
    let current_day = local.div_euclid(DAY);
    let rollover_at = current_day * DAY + i64::from(rollover.unwrap_or(4)) * 3600;
    let passed = local >= rollover_at;
    let (mut today, next) = match (rollover, creation_offset) {
        (None, _) => {
            let day = (now - creation) / DAY;
            (day, creation + (day + 1) * DAY)
        }
        (Some(rollover), None) => {
            let first_local = creation - offset;
            let first_rollover = first_local.div_euclid(DAY) * DAY + i64::from(rollover) * 3600;
            (
                (local - first_rollover) / DAY,
                rollover_at + if passed { DAY } else { 0 } + offset,
            )
        }
        (Some(_), Some(first_offset)) => {
            let first_day = (creation - i64::from(first_offset) * 60).div_euclid(DAY);
            (
                current_day - first_day - i64::from(!passed),
                rollover_at + if passed { DAY } else { 0 } + offset,
            )
        }
    };
    today = today.max(0);
    if next <= now || next - now > DAY {
        return None;
    }
    let elapsed_days = if last_review > 0 && next > last_review {
        ((next - last_review) / DAY) as u32
    } else {
        0
    };
    Some(Time {
        now,
        today: today as u32,
        seconds_until_rollover: (next - now) as u32,
        elapsed_days,
    })
}

/// # Safety
/// Database must be an open sqlite3 connection; output must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_study_time(
    db: *mut c_void,
    now: i64,
    offset_minutes_west: c_int,
    last_review: i64,
    output: *mut Time,
) -> bool {
    if db.is_null() || output.is_null() {
        return false;
    }
    // SAFETY: The checked database is open throughout this collection metadata query.
    let Some(statement) = (unsafe { Statement::prepare(db, c"select crt from col") }) else {
        return false;
    };
    if statement.step() != SQLITE_ROW {
        return false;
    }
    // SAFETY: The successful row contains exactly the requested creation column at index zero.
    let creation = unsafe { sqlite3_column_int64(statement.0, 0) };
    drop(statement);
    // SAFETY: The same open database remains valid during the nested configuration lookup.
    let Ok(rollover) = (unsafe { config_integer(db, c"rollover") }) else {
        return false;
    };
    // SAFETY: The connection is retained and the creation offset key is a static C string.
    let Ok(creation_offset) = (unsafe { config_integer(db, c"creationOffset") }) else {
        return false;
    };
    let Some(time) = study_time(
        CollectionClock {
            creation,
            rollover,
            creation_offset,
        },
        now,
        offset_minutes_west,
        last_review,
    ) else {
        return false;
    };
    // SAFETY: The caller supplies a writable time slot and all statement guards have been released.
    unsafe { output.write(time) };
    true
}
