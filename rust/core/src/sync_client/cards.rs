use super::{
    Card, Json, MaybeUninit, Pending, RawJson, anki_card_clear, anki_collection_card,
    cJSON_GetArraySize, cJSON_IsArray, cJSON_ReplaceItemViaPointer, duplicate, find_row, integer,
};

pub(super) struct Update {
    pub(super) card_id: i64,
    pub(super) note_id: i64,
    pub(super) log_id: i64,
    pub(super) deck_id: i64,
    pub(super) stamp: i64,
    reps: i64,
}
impl Update {
    pub(super) fn parse(card: RawJson, log: RawJson) -> Option<Self> {
        // SAFETY: The retained record owns the optional child and the array test precedes the length check.
        if !unsafe { cJSON_IsArray(card) != 0 && cJSON_GetArraySize(card) == 18 } {
            return None;
        }
        let card_id = integer(card, 0)?;
        let note_id = integer(card, 1)?;
        if card_id != integer(log, 1)? {
            return None;
        }
        let log_id = integer(log, 0)?;
        let deck_id = integer(card, 2)?;
        let stamp = integer(card, 4)?;
        let reps = integer(card, 11)?;
        Some(Self {
            card_id,
            note_id,
            log_id,
            deck_id,
            stamp,
            reps,
        })
    }

    pub(super) fn apply(&self, p: &Pending, card: RawJson) -> Option<()> {
        let Self {
            card_id,
            deck_id,
            stamp,
            reps,
            ..
        } = *self;
        let cards = p.cards.as_ref()?;
        let mut current = MaybeUninit::<Card>::uninit();
        // SAFETY: The pending session retains an open snapshot and current reserves one card output.
        let status = unsafe { anki_collection_card(p.db, card_id, current.as_mut_ptr()) };
        if status != 0 && status != 12 {
            return None;
        }
        let update = if status == 0 {
            // SAFETY: A successful card lookup initialized every field and transferred owned strings.
            let mut current = unsafe { current.assume_init() };
            let update = current.deck_id == deck_id
                && (current.modified < stamp
                    || (current.modified == stamp && i64::from(current.reps) < reps));
            // SAFETY: The update comparison has finished and this scope owns the temporary card fields.
            unsafe {
                anki_card_clear(&mut current);
            }
            update
        } else {
            false
        };
        if update {
            self.store(cards, card)?;
        }
        Some(())
    }
    fn store(&self, cards: &Json, card: RawJson) -> Option<()> {
        let Self {
            card_id,
            stamp,
            reps,
            ..
        } = *self;
        let previous = find_row(cards.0, card_id, false);
        let copy = duplicate(card)?;
        if previous.is_null() {
            cards.push(copy)?;
        } else {
            let previous_mod = integer(previous, 4)?;
            let previous_reps = integer(previous, 11)?;
            if stamp > previous_mod || (stamp == previous_mod && reps > previous_reps) {
                // SAFETY: The previous row belongs to this array, and copy transfers ownership only on success.
                if unsafe { cJSON_ReplaceItemViaPointer(cards.0, previous, copy.0) } == 0 {
                    return None;
                }
                core::mem::forget(copy);
            }
        }
        Some(())
    }
}
