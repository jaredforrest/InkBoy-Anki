//! Decode persisted Anki deck settings and FSRS configuration.
use crate::{
    protobuf::{Field, Reader, proto_float},
    scheduler::Config,
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr, slice,
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DeckConfig {
    pub scheduler: Config,
    pub new_per_day: u32,
    pub reviews_per_day: u32,
    pub bury_new: bool,
    pub bury_reviews: bool,
    pub bury_learning: bool,
    pub cap_answer_seconds: u32,
    pub config_id: i64,
    pub last_day_studied: u32,
    pub new_studied: u32,
    pub review_studied: u32,
    pub milliseconds_studied: u32,
}
crate::target_abi::layout!(DeckConfig, ANKI_DECK_CONFIG_T_SIZE, ANKI_DECK_CONFIG_T_ALIGN,
    scheduler => ANKI_DECK_CONFIG_T_scheduler,
    new_per_day => ANKI_DECK_CONFIG_T_new_per_day,
    reviews_per_day => ANKI_DECK_CONFIG_T_reviews_per_day,
    bury_new => ANKI_DECK_CONFIG_T_bury_new,
    bury_reviews => ANKI_DECK_CONFIG_T_bury_reviews,
    bury_learning => ANKI_DECK_CONFIG_T_bury_learning,
    cap_answer_seconds => ANKI_DECK_CONFIG_T_cap_answer_seconds,
    config_id => ANKI_DECK_CONFIG_T_config_id,
    last_day_studied => ANKI_DECK_CONFIG_T_last_day_studied,
    new_studied => ANKI_DECK_CONFIG_T_new_studied,
    review_studied => ANKI_DECK_CONFIG_T_review_studied,
    milliseconds_studied => ANKI_DECK_CONFIG_T_milliseconds_studied,
);
pub(crate) fn reader(bytes: &[u8]) -> Reader {
    Reader {
        cursor: bytes.as_ptr(),
        end: unsafe { bytes.as_ptr().add(bytes.len()) },
    }
}
pub(crate) fn field() -> Field {
    Field {
        field: 0,
        wire: 0,
        integer: 0,
        bytes: ptr::null(),
        length: 0,
    }
}
pub(crate) fn fields(bytes: &[u8], mut callback: impl FnMut(&Field) -> Option<()>) -> Option<()> {
    let mut r = reader(bytes);
    let mut f = field();
    loop {
        match unsafe { r.next(&mut f) } {
            0 => return Some(()),
            1 => callback(&f)?,
            _ => return None,
        }
    }
}
fn id(bytes: &[u8]) -> Option<i64> {
    let mut r = reader(bytes);
    let mut f = field();
    while unsafe { r.next(&mut f) } > 0 {
        if f.field == 2 {
            return None;
        }
        if f.field != 1 || f.wire != 2 {
            continue;
        }
        let mut nested = Reader {
            cursor: f.bytes,
            end: unsafe { f.bytes.add(f.length) },
        };
        while unsafe { nested.next(&mut f) } > 0 {
            if f.field == 1 && f.wire == 0 && f.integer <= i64::MAX as u64 {
                return (f.integer > 0).then_some(f.integer as i64);
            }
        }
        return None;
    }
    None
}
fn append(f: &Field, values: &mut [f32], count: &mut usize) -> Option<()> {
    if f.wire == 5 {
        let dst = values.get_mut(*count)?;
        if !unsafe { proto_float(f, dst) } {
            return None;
        }
        *count += 1;
        return Some(());
    }
    if f.wire != 2 || !f.length.is_multiple_of(4) {
        return None;
    }
    for bytes in unsafe { slice::from_raw_parts(f.bytes, f.length) }
        .as_chunks::<4>()
        .0
    {
        let value = f32::from_le_bytes(*bytes);
        if !value.is_finite() {
            return None;
        }
        *values.get_mut(*count)? = value;
        *count += 1;
    }
    Some(())
}
fn floating(f: &Field) -> Option<f32> {
    let mut value = 0.0;
    unsafe { proto_float(f, &mut value) }.then_some(value)
}
unsafe extern "C" {
    fn logf(value: f32) -> f32;
}
fn settings(bytes: &[u8], config: &mut DeckConfig) -> Option<()> {
    let mut learn = [0.; 32];
    let mut relearn = [0.; 32];
    let mut w4 = [0.; 17];
    let mut w5 = [0.; 19];
    let mut w6 = [0.; 21];
    let (mut lc, mut rc, mut c4, mut c5, mut c6) = (0, 0, 0, 0, 0);
    config.scheduler.leech_suspend = true;
    fields(bytes, |f| {
        match f.field {
            1 => append(f, &mut learn, &mut lc)?,
            2 => append(f, &mut relearn, &mut rc)?,
            3 => append(f, &mut w4, &mut c4)?,
            5 => append(f, &mut w5, &mut c5)?,
            6 => append(f, &mut w6, &mut c6)?,
            11 => config.scheduler.initial_ease = floating(f)?,
            12 => config.scheduler.easy_multiplier = floating(f)?,
            13 => config.scheduler.hard_multiplier = floating(f)?,
            14 => config.scheduler.lapse_multiplier = floating(f)?,
            15 => config.scheduler.interval_multiplier = floating(f)?,
            37 => config.scheduler.desired_retention = floating(f)?,
            _ if f.wire == 0 => match f.field {
                9 => config.new_per_day = f.integer as u32,
                10 => config.reviews_per_day = f.integer as u32,
                17 => config.scheduler.minimum_lapse_interval = f.integer as u32,
                18 => config.scheduler.graduating_good = f.integer as u32,
                19 => config.scheduler.graduating_easy = f.integer as u32,
                16 => config.scheduler.maximum_interval = f.integer as u32,
                21 => config.scheduler.leech_suspend = f.integer == 0,
                22 => config.scheduler.leech_threshold = f.integer as u32,
                24 => config.cap_answer_seconds = f.integer as u32,
                27 => config.bury_new = f.integer != 0,
                28 => config.bury_reviews = f.integer != 0,
                29 => config.bury_learning = f.integer != 0,
                _ => (),
            },
            _ => (),
        };
        Some(())
    })?;
    let weights = &mut config.scheduler.weights;
    if c6 != 0 {
        if c6 != 21 {
            return None;
        }
        *weights = w6;
    } else if c5 == 19 {
        weights[..19].copy_from_slice(&w5);
        weights[19] = 0.;
        weights[20] = 0.5;
    } else if c4 == 17 {
        weights[..17].copy_from_slice(&w4);
        weights[4] += weights[5] * 2.;
        weights[5] = unsafe { logf(weights[5] * 3. + 1.) } / 3.;
        weights[6] += 0.5;
        weights[17..20].fill(0.);
        weights[20] = 0.5;
    } else if c4 != 0 || c5 != 0 {
        return None;
    }
    config.scheduler.learning_count = lc as u32;
    config.scheduler.relearning_count = rc as u32;
    for (steps, values) in [
        (&mut config.scheduler.learning_steps, &learn[..lc]),
        (&mut config.scheduler.relearning_steps, &relearn[..rc]),
    ] {
        for (step, value) in steps.iter_mut().zip(values) {
            if *value <= 0. || *value > 365. * 1440. {
                return None;
            }
            *step = (*value * 60.) as u32;
        }
    }
    (config.scheduler.desired_retention > 0.
        && config.scheduler.desired_retention < 1.
        && config.scheduler.maximum_interval > 0)
        .then_some(())
}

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
unsafe fn read(db: *mut c_void, deck_id: i64, config: &mut DeckConfig) -> Result<(), c_int> {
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
