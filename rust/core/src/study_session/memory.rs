use super::{
    Card, Config, Json, Memory, Session, Statement, Time, anki_study_time,
    cJSON_DeleteItemFromObjectCaseSensitive, cJSON_IsNumber, cJSON_IsObject,
    cJSON_PrintUnformatted, free, fsrs, sqlite3_column_int,
    sqlite3_column_int64,
};

fn estimate(card: &Card, config: &Config) -> Memory {
    let w = &config.weights;
    let decay = -w[20];
    let factor = fsrs::powf(0.9, 1. / decay) - 1.;
    let stability = 0.0001_f32.max(card.interval as f32 * factor / factor);
    let ease = if card.factor != 0 {
        card.factor as f32 / 1000.
    } else {
        2.5
    };
    let denominator = fsrs::expf(w[8]) * fsrs::powf(stability, -w[9]) * fsrs::expm1f(0.1 * w[10]);
    let estimate = 11. - (ease - 1.) / denominator;
    // Preserve the lower bound for indeterminate estimates (e.g. zero weights).
    let difficulty = if estimate.is_nan() {
        1.
    } else {
        estimate.clamp(1., 10.)
    };
    Memory {
        stability,
        difficulty,
    }
}
fn replay(session: &Session, card: &Card, config: &Config) -> Option<Memory> {
    // SAFETY: The open session outlives the statement which binds the card identifier by value.
    let stmt = unsafe {
        Statement::prepare(
            session.db,
            c"select id,ease from revlog where cid=? and ease between 1 and 4 order by id",
            Some(card.id),
        )
    }
    .ok()?;
    let (mut memory, mut previous_day) = (None, 0);
    loop {
        match stmt.step() {
            101 => break,
            100 => (),
            _ => return None,
        }
        // SAFETY: The active ordered row returns its review timestamp at column zero.
        let stamp = unsafe { sqlite3_column_int64(stmt.0, 0) } / 1000;
        let mut time = Time::default();
        // SAFETY: The database remains open and the time result is a distinct local output.
        if !unsafe { anki_study_time(session.db, stamp, session.offset_minutes_west, 0, &mut time) }
        {
            continue;
        }
        let days = if memory.is_some() {
            time.today.saturating_sub(previous_day)
        } else {
            0
        };
        memory =
            Some(fsrs::next(
                &config.weights,
                memory,
                days,
                // SAFETY: The same two-column row provides the filtered review ease at index one.
                unsafe { sqlite3_column_int(stmt.0, 1) } as u32,
            )?);
        previous_day = time.today;
    }
    Some(memory.unwrap_or_else(|| estimate(card, config)))
}
pub(super) fn recover_memory(session: &Session, card: &mut Card, config: &Config) -> Option<()> {
    if !config.fsrs_enabled || card.kind == 0 {
        return Some(());
    }
    let data = super::card_json(card, Json::object)?;
    // SAFETY: The owned parse result remains live while checking its JSON kind.
    if unsafe { cJSON_IsObject(data.0) } == 0 {
        return None;
    }
    // SAFETY: The object retains the optional stability number through this type check.
    if unsafe { cJSON_IsNumber(data.get(c"s")) } != 0
        // SAFETY: The difficulty child belongs to the same unmodified JSON object.
        && unsafe { cJSON_IsNumber(data.get(c"d")) } != 0
    {
        return Some(());
    }
    let memory = replay(session, card, config)?;
    store_memory(card, &data, memory)
}

fn store_memory(card: &mut Card, data: &Json, memory: Memory) -> Option<()> {
    if !memory.stability.is_finite() || !memory.difficulty.is_finite() {
        return None;
    }
    // SAFETY: No child borrow remains while replacing the two memory fields in the owned object.
    unsafe {
        cJSON_DeleteItemFromObjectCaseSensitive(data.0, c"s".as_ptr());
        cJSON_DeleteItemFromObjectCaseSensitive(data.0, c"d".as_ptr());
    }
    data.add(c"s", Json::number(memory.stability as f64)?)?;
    data.add(c"d", Json::number(memory.difficulty as f64)?)?;
    // SAFETY: The updated JSON tree remains live during serialization into separate storage.
    let encoded = unsafe { cJSON_PrintUnformatted(data.0) };
    if encoded.is_null() {
        return None;
    }
    // SAFETY: The old field was independently allocated by the collection or default cJSON allocator.
    unsafe {
        free(card.data.cast());
    }
    card.data = encoded;
    Some(())
}
