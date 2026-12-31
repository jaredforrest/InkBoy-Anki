use super::{
    Card, Config, Json, Memory, Session, Statement, Time, anki_study_time,
    cJSON_DeleteItemFromObjectCaseSensitive, cJSON_IsNumber, cJSON_IsObject, cJSON_Parse,
    cJSON_PrintUnformatted, expf, expm1f, free, fsrs, powf, sqlite3_column_int,
    sqlite3_column_int64,
};

fn estimate(card: &Card, config: &Config) -> Memory {
    let w = &config.weights;
    let decay = -w[20];
    let factor = unsafe { powf(0.9, 1. / decay) } - 1.;
    let stability =
        0.0001_f32.max(card.interval as f32 * factor / (unsafe { powf(0.9, 1. / decay) } - 1.));
    let ease = if card.factor != 0 {
        card.factor as f32 / 1000.
    } else {
        2.5
    };
    let denominator = unsafe { expf(w[8]) * powf(stability, -w[9]) * expm1f(0.1 * w[10]) };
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
        let stamp = unsafe { sqlite3_column_int64(stmt.0, 0) } / 1000;
        let mut time = Time::default();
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
    let data = if card.data.is_null() || unsafe { *card.data } == 0 {
        Json::object()?
    } else {
        Json::new(unsafe { cJSON_Parse(card.data) })?
    };
    if unsafe { cJSON_IsObject(data.0) } == 0 {
        return None;
    }
    if unsafe { cJSON_IsNumber(data.get(c"s")) } != 0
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
    unsafe {
        cJSON_DeleteItemFromObjectCaseSensitive(data.0, c"s".as_ptr());
        cJSON_DeleteItemFromObjectCaseSensitive(data.0, c"d".as_ptr());
    }
    data.add(c"s", Json::number(memory.stability as f64)?)?;
    data.add(c"d", Json::number(memory.difficulty as f64)?)?;
    let encoded = unsafe { cJSON_PrintUnformatted(data.0) };
    if encoded.is_null() {
        return None;
    }
    unsafe {
        free(card.data.cast());
    }
    card.data = encoded;
    Some(())
}
