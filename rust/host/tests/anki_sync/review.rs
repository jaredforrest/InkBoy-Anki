use super::{CStr, Card, Connection, DeckConfig, Grade, Roundtrip, Session, millis, now, ptr};
impl Roundtrip<'_> {
    fn open_review(&self) -> (Session, Card, DeckConfig) {
        // SAFETY: Session and Card contain only zero-valid scalar, array and raw pointer fields.
        // The snapshot and journal C strings are owned by this fixture through session close.
        unsafe {
            let mut session: Session = std::mem::zeroed();
            let card: Card = std::mem::zeroed();
            let config = DeckConfig::default();
            assert_eq!(
                (self.firmware.anki_study_open)(
                    &mut session,
                    self.snap.as_ptr(),
                    self.log.as_ptr(),
                    now(),
                    0
                ),
                0
            );
            (session, card, config)
        }
    }

    pub(super) fn verify_layouts(
        &mut self,
        session: &mut Session,
        card: &mut Card,
        config: &mut DeckConfig,
    ) {
        // SAFETY: The live session and output buffers are exclusive. Read each layout before clearing its card.
        unsafe {
            for (deck, layout) in [
                (
                    c"General Knowledge",
                    c"inkboy:v2:front=text(0);back=text(1)",
                ),
                (c"Automatic Basic", c"inkboy:v1:front=0;back=1"),
            ] {
                assert_eq!(
                    (self.firmware.anki_study_next)(session, deck.as_ptr(), card, config),
                    0
                );
                assert_eq!(CStr::from_ptr(card.layout.as_ptr()), layout);
                (self.firmware.anki_card_clear)(card);
            }
            let db = Connection::open(&self.snapshot).unwrap();
            let reverse: i64 = db
                .query_row(
                    "select c.id from cards c join notes n on n.id=c.nid
                 where n.flds='one'||char(31)||'uno' and c.ord=1",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            drop(db);
            let mut native = ptr::null_mut();
            assert_eq!(
                (self.firmware.anki_collection_open)(self.snap.as_ptr(), &mut native),
                0
            );
            assert_eq!(
                (self.firmware.anki_collection_card)(native, reverse, card),
                0
            );
            assert_eq!(
                CStr::from_ptr(card.layout.as_ptr()),
                c"inkboy:v1:front=1;back=0"
            );
            (self.firmware.anki_card_clear)(card);
            assert_eq!((self.firmware.sqlite3_close)(native), 0);
        }
    }
    pub(super) fn review(&mut self) {
        // SAFETY: The session owns the successful card result until clear. Grade before releasing its fields.
        unsafe {
            let (mut session, mut card, mut config) = self.open_review();
            self.verify_layouts(&mut session, &mut card, &mut config);
            assert_eq!(
                (self.firmware.anki_study_next)(
                    &mut session,
                    c"Unit Conversions".as_ptr(),
                    &mut card,
                    &mut config
                ),
                0
            );
            assert_eq!(
                CStr::from_ptr(card.fields).to_str().unwrap(),
                "15 ml\x1f1.01 tbsp"
            );
            assert_eq!(config.new_per_day, 20);
            assert_eq!(config.reviews_per_day, 200);
            assert_eq!(&config.scheduler.learning_steps[..2], &[60, 600]);
            assert!((config.scheduler.desired_retention - 0.9).abs() < 0.0001);
            assert!((self.firmware.anki_submit_grade)(
                &mut session,
                self.log.as_ptr(),
                &mut card,
                &config,
                Grade {
                    review_id: millis(),
                    rating: 3,
                    duration: 2000
                },
            ));
            (self.firmware.anki_card_clear)(&mut card);
            (self.firmware.anki_study_close)(&mut session);
        }
    }
    pub(super) fn resume(&mut self) {
        // SAFETY: Snapshot and journal stay live through sync confirmation, after the card and session are released.
        unsafe {
            let (mut session, mut card, mut config) = self.open_review();
            assert_eq!(
                (self.firmware.anki_study_next)(
                    &mut session,
                    c"Unit Conversions".as_ptr(),
                    &mut card,
                    &mut config
                ),
                0
            );
            assert_eq!(
                CStr::from_ptr(card.fields).to_str().unwrap(),
                "43 °F\x1f6.11 °C"
            );
            (self.firmware.anki_card_clear)(&mut card);
            (self.firmware.anki_study_close)(&mut session);
            assert!(!(self.firmware.anki_sync_confirm)(
                self.snap.as_ptr(),
                self.log.as_ptr()
            ));
        }
    }
    pub(super) fn grade_leech(&mut self) {
        // SAFETY: The selected card and session remain live through grading. The journal path belongs to this fixture.
        unsafe {
            let (mut session, mut card, mut config) = self.open_review();
            assert_eq!(
                (self.firmware.anki_study_next)(
                    &mut session,
                    c"Mandarin Bridge".as_ptr(),
                    &mut card,
                    &mut config
                ),
                0
            );
            assert!((self.firmware.anki_submit_grade)(
                &mut session,
                self.log.as_ptr(),
                &mut card,
                &config,
                Grade {
                    review_id: millis() + 1,
                    rating: 1,
                    duration: 2000
                },
            ));
            (self.firmware.anki_card_clear)(&mut card);
            (self.firmware.anki_study_close)(&mut session);
        }
    }
}
