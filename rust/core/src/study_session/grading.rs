use super::{
    CStr, Card, DeckConfig, Json, Session, State, Statement, Time, anki_review_record,
    anki_study_time, c_char, cJSON_PrintUnformatted, cJSON_free, journal, number,
    pending, recover_memory, sqlite3_column_int64,
};

fn lookup_last_review(session: &Session, card: &Card, data: &Option<Json>) -> Option<i64> {
    let mut last_review = data
        .as_ref()
        .and_then(|d| number(d.get(c"lrt")))
        .unwrap_or(0);
    if last_review == 0 && card.kind != 0 {
        // SAFETY: The session retains the open database and prepare binds the card ID by value.
        if let Ok(stmt) = unsafe {
            Statement::prepare(
                session.db,
                c"select max(id) from revlog where cid=?",
                Some(card.id),
            )
        } {
            if stmt.step() == 100 {
                // SAFETY: The aggregate query produced its single max-id column before this read.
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
    journal: &CStr,
    card: &mut Card,
    config: &DeckConfig,
    Grade {
        review_id,
        rating,
        mut duration,
    }: Grade,
) -> Option<()> {
    recover_memory(session, card, &config.scheduler)?;
    let data = super::card_json(card, || None);
    let last_review = lookup_last_review(session, card, &data)?;
    let now = review_id / 1000;
    let mut time = Time::default();
    if now < session.time.now
        // SAFETY: The open session outlives the lookup and time is an exclusive local result.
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
    // SAFETY: The loaded card owns its fields and both schedule inputs stay live through serialization.
    let record = Json::new(unsafe {
        anki_review_record(card, &config.scheduler, &time, review_id, rating, duration)
    })?;
    // SAFETY: The owned review object remains live while cJSON allocates the print buffer.
    let payload = unsafe { cJSON_PrintUnformatted(record.0) };
    if payload.is_null() {
        return None;
    }
    // SAFETY: Successful cJSON printing returns a terminated string owned until cJSON_free below.
    let length = unsafe { CStr::from_ptr(payload) }.to_bytes().len();
    // SAFETY: The caller retains the journal path and the encoded record stays live until append returns.
    let ok = unsafe { journal::anki_journal_append(journal.as_ptr(), payload.cast(), length) } == State::Ok;
    // SAFETY: The record has been synchronously consumed and its print buffer is released exactly once.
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
        // SAFETY: The caller grants disjoint session and card access and an initialized deck configuration.
        (unsafe { (session.as_mut(), card.as_mut(), config.as_ref()) })
    else {
        return false;
    };
    !session.db.is_null()
        && !journal.is_null()
        && grade(
            session,
            // SAFETY: The journal pointer is non-null and terminated throughout grading.
            unsafe { CStr::from_ptr(journal) },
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
