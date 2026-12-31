use super::{Connection, DeckConfig, Roundtrip, Value, ptr};
impl Roundtrip<'_> {
    pub(super) fn check_merged(&mut self) {
        // SAFETY: Open writes to a fresh handle. Read into an exclusive config and close the handle exactly once.
        unsafe {
            let mut native = ptr::null_mut();
            let mut config = DeckConfig::default();
            let db = Connection::open(&self.snapshot).unwrap();
            assert_eq!(
                db.query_row("select count(*) from revlog", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                3
            );
            let reviewed = db.query_row(
                "select count(*) from cards c join notes n on n.id=c.nid
                 where n.flds in ('15 ml'||char(31)||'1.01 tablespoons','43 °F'||char(31)||'6.11 °C')
                 and c.reps=1", [], |r|r.get::<_,i64>(0)).unwrap();
            assert_eq!(reviewed, 2);
            let deck_id: i64 = db
                .query_row(
                    "select did from cards c join notes n on n.id=c.nid
                 where n.flds='15 ml'||char(31)||'1.01 tablespoons'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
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
            let (queue, remaining, data): (i32, i32, String) = db
                .query_row(
                    "select c.queue,c.left,c.data from cards c join notes n on n.id=c.nid
             where n.flds='15 ml'||char(31)||'1.01 tablespoons'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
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
}
