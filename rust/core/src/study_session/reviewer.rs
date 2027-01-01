use super::{
    CStr, Card, DeckConfig, MaybeUninit, Session, anki_card_clear, anki_study_close,
    anki_study_open, c_int,
};
use super::{
    grading::{Grade, grade},
    selection::next,
};
/// Owned reviewer session used by the firmware UI. The C ABI remains available
/// for external compatibility tests; Rust callers receive owned values.
pub(crate) struct ReviewSession<'a> {
    inner: Session,
    journal: &'a CStr,
}

pub(crate) struct ReviewCard {
    pub(crate) card: Card,
    config: DeckConfig,
}

impl ReviewCard {
    fn empty() -> Self {
        // SAFETY: Card consists solely of integers, C strings represented by
        // nullable pointers and an array of bytes, so zero is an empty card.
        Self {
            card: unsafe { MaybeUninit::zeroed().assume_init() },
            config: DeckConfig::default(),
        }
    }
}

impl Drop for ReviewCard {
    fn drop(&mut self) {
        // SAFETY: This object owns the card's allocated strings.
        unsafe {
            anki_card_clear(&mut self.card);
        }
    }
}

impl<'a> ReviewSession<'a> {
    pub(crate) fn open(
        snapshot: &CStr,
        journal: &'a CStr,
        now: i64,
        offset: c_int,
    ) -> Result<Self, c_int> {
        let mut inner = MaybeUninit::<Session>::uninit();
        // SAFETY: The FFI initializes the session on success, and handles cleanup on failure.
        let status = unsafe {
            anki_study_open(
                inner.as_mut_ptr(),
                snapshot.as_ptr(),
                journal.as_ptr(),
                now,
                offset,
            )
        };
        if status != 0 {
            return Err(status);
        }
        Ok(Self {
            // SAFETY: Opening initialized every field and transferred the pending records and database.
            inner: unsafe { inner.assume_init() },
            journal,
        })
    }

    pub(crate) fn next(&mut self, filter: &CStr) -> Result<ReviewCard, c_int> {
        let mut card = ReviewCard::empty();
        // SAFETY: The session is open and both outputs are valid writable Rust objects.
        unsafe {
            next(
                &self.inner,
                filter.as_ptr(),
                &mut card.card,
                &mut card.config,
            )
        }?;
        Ok(card)
    }

    pub(crate) fn grade(
        &mut self,
        card: &mut ReviewCard,
        at: i64,
        rating: crate::review_controls::Rating,
        duration: u32,
    ) -> bool {
        grade(
            &mut self.inner,
            self.journal,
            &mut card.card,
            &card.config,
            Grade {
                review_id: at,
                rating: rating as u32,
                duration,
            },
        )
        .is_some()
    }
}

impl Drop for ReviewSession<'_> {
    fn drop(&mut self) {
        // SAFETY: The session owns the open database and pending records.
        unsafe {
            anki_study_close(&mut self.inner);
        }
    }
}
