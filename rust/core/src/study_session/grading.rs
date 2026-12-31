use super::{
    CStr, Card, DeckConfig, Json, Session, State, Statement, Time, anki_review_record,
    anki_study_time, c_char, cJSON_Parse, cJSON_PrintUnformatted, cJSON_free, journal, number,
    pending, recover_memory, sqlite3_column_int64,
};

fn lookup_last_review(session: &Session, card: &Card, data: &Option<Json>) -> Option<i64> {
    let mut last_review = data
        .as_ref()
        .and_then(|d| number(d.get(c"lrt")))
        .unwrap_or(0);
    if last_review == 0 && card.kind != 0 {
        if let Ok(stmt) = unsafe {
            Statement::prepare(
                session.db,
                c"select max(id) from revlog where cid=?",
                Some(card.id),
            )
        } {
            if stmt.step() == 100 {
                last_review = unsafe { sqlite3_column_int64(stmt.0, 0) } / 1000;
            }
        } else {
            return None;
        }
    }
    Some(last_review)
}
pub(super) struct Grade {
    pub(super) review_id: i64,
    pub(super) rating: u32,
    pub(super) duration: u32,
}
pub(super) fn grade(
    session: &mut Session,
    journal: *const c_char,
    card: &mut Card,
    config: &DeckConfig,
    Grade {
        review_id,
        rating,
        mut duration,
    }: Grade,
) -> Option<()> {
    recover_memory(session, card, &config.scheduler)?;
    let data = if card.data.is_null() || unsafe { *card.data } == 0 {
        None
    } else {
        Json::new(unsafe { cJSON_Parse(card.data) })
    };
    let last_review = lookup_last_review(session, card, &data)?;
    let now = review_id / 1000;
    let mut time = Time::default();
    if now < session.time.now
        || !unsafe {
            anki_study_time(
                session.db,
                now,
                session.offset_minutes_west,
                last_review,
                &mut time,
            )
        }
    {
        return None;
    }
    if config.cap_answer_seconds != 0 && duration / 1000 > config.cap_answer_seconds {
        duration = config.cap_answer_seconds * 1000;
    }
    let record = Json::new(unsafe {
        anki_review_record(card, &config.scheduler, &time, review_id, rating, duration)
    })?;
    let payload = unsafe { cJSON_PrintUnformatted(record.0) };
    if payload.is_null() {
        return None;
    }
    let length = unsafe { CStr::from_ptr(payload) }.to_bytes().len();
    let ok = unsafe { journal::anki_journal_append(journal, payload.cast(), length) } == State::Ok;
    unsafe {
        cJSON_free(payload.cast());
    }
    if !ok {
        return None;
    }
    pending(session).push(record)?;
    session.time = time;
    Some(())
}
/// # Safety
/// Session must be open, card and config valid, journal a C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_study_grade(
    session: *mut Session,
    journal: *const c_char,
    card: *mut Card,
    config: *const DeckConfig,
    review_id: i64,
    rating: u32,
    duration: u32,
) -> bool {
    let (Some(session), Some(card), Some(config)) =
        (unsafe { (session.as_mut(), card.as_mut(), config.as_ref()) })
    else {
        return false;
    };
    !session.db.is_null()
        && !journal.is_null()
        && grade(
            session,
            journal,
            card,
            config,
            Grade {
                review_id,
                rating,
                duration,
            },
        )
        .is_some()
}
