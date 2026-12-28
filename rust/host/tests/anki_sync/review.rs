use super::*;
impl Roundtrip<'_> {
    pub(super) fn verify_layouts(
        &mut self,
        session: &mut Session,
        card: &mut Card,
        config: &mut DeckConfig,
    ) {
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
            let reverse:i64=db.query_row("select c.id from cards c join notes n on n.id=c.nid where n.flds='one'||char(31)||'uno' and c.ord=1",[],|r|r.get(0)).unwrap();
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
        unsafe {
            let mut session: Session = std::mem::zeroed();
            let mut card: Card = std::mem::zeroed();
            let mut config = DeckConfig::default();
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
            assert!((self.firmware.anki_study_grade)(
                &mut session,
                self.log.as_ptr(),
                &mut card,
                &config,
                millis(),
                3,
                2000
            ));
            (self.firmware.anki_card_clear)(&mut card);
            (self.firmware.anki_study_close)(&mut session);
        }
    }
    pub(super) fn resume(&mut self) {
        unsafe {
            let mut session: Session = std::mem::zeroed();
            let mut card: Card = std::mem::zeroed();
            let mut config = DeckConfig::default();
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
    pub(super) fn check_merged(&mut self) {
        unsafe {
            let mut native = ptr::null_mut();
            let mut config = DeckConfig::default();
            let db = Connection::open(&self.snapshot).unwrap();
            assert_eq!(
                db.query_row("select count(*) from revlog", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                3
            );
            assert_eq!(db.query_row("select count(*) from cards c join notes n on n.id=c.nid where n.flds in ('15 ml'||char(31)||'1.01 tablespoons','43 °F'||char(31)||'6.11 °C') and c.reps=1",[],|r|r.get::<_,i64>(0)).unwrap(),2);
            let deck_id:i64=db.query_row("select did from cards c join notes n on n.id=c.nid where n.flds='15 ml'||char(31)||'1.01 tablespoons'",[],|r|r.get(0)).unwrap();
            assert_eq!(
                (self.firmware.anki_collection_open)(self.snap.as_ptr(), &mut native),
                0
            );
            assert_eq!(
                (self.firmware.anki_deck_config_read)(native, deck_id, &mut config),
                0
            );
            assert_eq!(config.new_studied, 2);
            assert_eq!((self.firmware.sqlite3_close)(native), 0);
            let (queue, remaining, data): (i32, i32, String) = db.query_row(
            "select c.queue,c.left,c.data from cards c join notes n on n.id=c.nid where n.flds='15 ml'||char(31)||'1.01 tablespoons'",
            [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
            assert_eq!((queue, remaining), (1, 1));
            assert!(
                (serde_json::from_str::<Value>(&data).unwrap()["s"]
                    .as_f64()
                    .unwrap()
                    - 2.3065)
                    .abs()
                    < 0.0001
            );
            drop(db);
        }
    }
    pub(super) fn grade_leech(&mut self) {
        unsafe {
            let mut session: Session = std::mem::zeroed();
            let mut card: Card = std::mem::zeroed();
            let mut config = DeckConfig::default();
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
            assert_eq!(
                (self.firmware.anki_study_next)(
                    &mut session,
                    c"Mandarin Bridge".as_ptr(),
                    &mut card,
                    &mut config
                ),
                0
            );
            assert!((self.firmware.anki_study_grade)(
                &mut session,
                self.log.as_ptr(),
                &mut card,
                &config,
                millis() + 1,
                1,
                2000
            ));
            (self.firmware.anki_card_clear)(&mut card);
            (self.firmware.anki_study_close)(&mut session);
        }
    }
}
