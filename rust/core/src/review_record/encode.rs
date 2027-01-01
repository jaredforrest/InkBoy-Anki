use super::{
    Card, Config, Json, MAX_SAFE_INTEGER, Memory, Printed, RawJson, Time, c_int,
    cJSON_AddBoolToObject, cJSON_CreateString, cJSON_DeleteItemFromObjectCaseSensitive,
    cJSON_IsObject, cJSON_Parse, json::numeric_value, number_array, ptr, round, scheduler,
};

fn old_card(card: &Card, data: &Json) -> scheduler::Card {
    let stability = numeric_value(data.get(c"s"));
    let difficulty = numeric_value(data.get(c"d"));
    scheduler::Card {
        kind: card.kind,
        queue: card.queue,
        due: i64::from(card.due),
        interval: card.interval as u32,
        ease: card.factor as u32,
        reps: card.reps as u32,
        lapses: card.lapses as u32,
        remaining: card.remaining as u32,
        has_memory: stability.is_some() && difficulty.is_some(),
        memory: Memory {
            stability: stability.unwrap_or_default() as f32,
            difficulty: difficulty.unwrap_or_default() as f32,
        },
    }
}

fn update_metadata(
    data: &Json,
    card: &Card,
    time: &Time,
    config: &Config,
    review: &scheduler::Review,
) -> Option<()> {
    if card.kind == 0 {
        data.set_number(c"pos", f64::from(card.due))?;
    }
    if config.fsrs_enabled {
        data.set_number(
            c"s",
            (round(review.card.memory.stability * 10000.0) / 10000.0) as f64,
        )?;
        data.set_number(
            c"d",
            (round(review.card.memory.difficulty * 1000.0) / 1000.0) as f64,
        )?;
        data.set_number(c"dr", f64::from(config.desired_retention))?;
        data.set_number(c"decay", f64::from(config.weights[20]))?;
    }
    data.set_number(c"lrt", time.now as f64)?;
    if !config.fsrs_enabled {
        for key in [c"s", c"d", c"dr", c"decay"] {
            // SAFETY: The parent owns its children. No reference to the removed value survives.
            unsafe { cJSON_DeleteItemFromObjectCaseSensitive(data.0, key.as_ptr()) };
        }
    }
    Some(())
}

fn card_row(data: &Json, card: &Card, time: &Time, review: &scheduler::Review) -> Option<Json> {
    let serialized = Printed::new(data)?;
    let row = number_array(&[
        card.id as f64,
        card.note_id as f64,
        card.deck_id as f64,
        card.ordinal as f64,
        time.now as f64,
        -1.0,
        review.card.kind as f64,
        review.card.queue as f64,
        review.card.due as f64,
        review.card.interval as f64,
        review.card.ease as f64,
        review.card.reps as f64,
        review.card.lapses as f64,
        review.card.remaining as f64,
        card.original_due as f64,
        card.original_deck_id as f64,
        card.flags as f64,
    ])?;
    // SAFETY: The printer owns a live C string and cJSON copies it into a new node.
    row.push(Json::new(unsafe { cJSON_CreateString(serialized.0) })?)?;
    Some(row)
}

unsafe fn read_metadata(card: &Card, review_id: i64, elapsed_ms: u32) -> Option<Json> {
    if !(1..=MAX_SAFE_INTEGER).contains(&review_id)
        || !(1..=MAX_SAFE_INTEGER).contains(&card.id)
        || card.original_deck_id != 0
        || card.original_due != 0
        || elapsed_ms > i32::MAX as u32
    {
        return None;
    }
    // SAFETY: Non-null card metadata points to a terminated string, including for empty data.
    let data = if card.data.is_null() || unsafe { *card.data } == 0 {
        Json::object()?
    } else {
        // SAFETY: The caller lends card.data through parsing and the parser returns a new tree.
        Json::new(unsafe { cJSON_Parse(card.data) })?
    };
    // SAFETY: Parsing or construction produced a live root with an owning handle.
    if unsafe { cJSON_IsObject(data.0) } == 0 {
        return None;
    }
    Some(data)
}

struct Grade {
    review_id: i64,
    rating: u32,
    elapsed_ms: u32,
}

unsafe fn record(card: &Card, config: &Config, time: &Time, grade: Grade) -> Option<Json> {
    let Grade {
        review_id,
        rating,
        elapsed_ms,
    } = grade;
    // SAFETY: The caller retains the card and its optional C metadata for the entire review.
    let data = unsafe { read_metadata(card, review_id, elapsed_ms) }?;
    let old = old_card(card, &data);
    let review = scheduler::review(config, &old, time, rating)?;
    update_metadata(&data, card, time, config, &review)?;
    let row = card_row(&data, card, time, &review)?;
    let record = Json::object()?;
    record.add(c"card", row)?;
    record.add(
        c"revlog",
        number_array(&[
            review_id as f64,
            card.id as f64,
            -1.0,
            rating as f64,
            review.interval as f64,
            review.last_interval as f64,
            review.factor as f64,
            elapsed_ms as f64,
            review.review_kind as f64,
        ])?,
    )?;
    record.set_number(c"day", time.today as f64)?;
    record.set_number(c"new", f64::from(u32::from(card.queue == 0)))?;
    record.set_number(
        c"review",
        f64::from(u32::from(card.queue == 2 || card.queue == 3)),
    )?;
    // SAFETY: The record is an owned object and the leech field name is a C literal.
    if unsafe { cJSON_AddBoolToObject(record.0, c"leech".as_ptr(), c_int::from(review.leech)) }
        .is_null()
    {
        return None;
    }
    Some(record)
}

/// # Safety
/// Card, config and time must be valid initialized objects. Optional card data
/// must remain a readable NUL-terminated string until encoding finishes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_review_record(
    card: *const Card,
    config: *const Config,
    time: *const Time,
    review_id: i64,
    rating: u32,
    elapsed_ms: u32,
) -> RawJson {
    let (Some(card), Some(config), Some(time)) =
        // SAFETY: Each non-null input is initialized and borrowed only for this call.
        (unsafe { (card.as_ref(), config.as_ref(), time.as_ref()) })
    else {
        return ptr::null_mut();
    };
    let grade = Grade {
        review_id,
        rating,
        elapsed_ms,
    };
    // SAFETY: The inputs were checked above and the card retains its metadata during encoding.
    unsafe { record(card, config, time, grade) }.map_or(ptr::null_mut(), Json::into_raw)
}
