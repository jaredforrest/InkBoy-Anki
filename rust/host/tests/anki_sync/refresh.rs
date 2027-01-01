use super::*;
impl Roundtrip<'_> {
    pub(super) fn download(&mut self) {
        // SAFETY: The client and NUL-terminated names live through each synchronous call.
        unsafe {
            assert!((self.firmware.anki_sync_download)(
                &mut self.client,
                self.snap.as_ptr()
            ));
            assert!(!(self.firmware.anki_sync_download)(
                &mut self.client,
                self.snap.as_ptr()
            ));
            // A corrupt current file must never prevent recovery from a good self.backup.
            let backup_path = self.root.join("backup.anki2");
            std::fs::copy(&self.snapshot, &backup_path).unwrap();
            std::fs::write(&self.snapshot, b"corrupt snapshot").unwrap();
            assert!((self.firmware.anki_sync_recover_snapshot)(
                self.snap.as_ptr(),
                self.backup.as_ptr()
            ));
            assert!(!backup_path.exists());
            assert!(
                Connection::open(&self.snapshot)
                    .unwrap()
                    .query_row("select count(*) from cards", [], |r| r.get::<_, i64>(0))
                    .unwrap()
                    > 0
            );
            let invalid = self.root.join("invalid.anki2");
            let invalid_c = path_c(&invalid);
            std::fs::write(&invalid, b"invalid backup").unwrap();
            assert!(!(self.firmware.anki_sync_recover_snapshot)(
                invalid_c.as_ptr(),
                self.backup.as_ptr()
            ));
            assert!(invalid.exists());
        }
    }
    pub(super) fn interrupted_push(&mut self) {
        // SAFETY: The client and four distinct paths stay live. The adapter is idle when modified.
        unsafe {
            let mut uploaded = 0;
            upload(self.endpoint, self.key, &self.phone);
            assert!(!(self.firmware.anki_sync_push)(
                &mut self.client,
                self.snap.as_ptr(),
                self.log.as_ptr(),
                &mut uploaded
            ));
            (*self.adapter.get()).drop_finish = true;
            assert!(!(self.firmware.anki_refresh_collection)(
                &mut self.client,
                RefreshPaths {
                    snapshot: self.snap.as_ptr(),
                    journal: self.log.as_ptr(),
                    temporary: self.staging.as_ptr(),
                    backup: self.backup.as_ptr()
                },
                &mut uploaded
            ));
            assert!(self.journal.exists());
            assert!((self.firmware.anki_refresh_collection)(
                &mut self.client,
                RefreshPaths {
                    snapshot: self.snap.as_ptr(),
                    journal: self.log.as_ptr(),
                    temporary: self.staging.as_ptr(),
                    backup: self.backup.as_ptr()
                },
                &mut uploaded
            ));
            assert_eq!(uploaded, 0);
            assert!(!self.journal.exists());
        }
    }
    pub(super) fn sync_leech(&mut self) {
        // SAFETY: Paths are distinct, uploaded is exclusive and adapter reads bracket the request.
        unsafe {
            let mut uploaded = 0;
            let previous_downloads = (*self.adapter.get()).downloads;
            assert!((self.firmware.anki_refresh_collection)(
                &mut self.client,
                RefreshPaths {
                    snapshot: self.snap.as_ptr(),
                    journal: self.log.as_ptr(),
                    temporary: self.staging.as_ptr(),
                    backup: self.backup.as_ptr()
                },
                &mut uploaded
            ));
            assert_eq!(uploaded, 1);
            assert_eq!((*self.adapter.get()).downloads - previous_downloads, 1);
            let db = Connection::open(&self.snapshot).unwrap();
            let queue: i64 = db
                .query_row(
                    "select queue from cards c join notes n on n.id=c.nid
                 where n.flds='什么'||char(31)||'what?'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(queue, -1);
            assert!(
                db.query_row(
                    "select tags from notes where flds='什么'||char(31)||'what?'",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap()
                .contains("leech")
            );
            drop(db);
        }
    }
    pub(super) fn repair(&mut self) {
        // SAFETY: The damaged database is closed and refresh borrows live paths and local output.
        unsafe {
            let mut uploaded = 0;
            // A readable col row is not enough: a snapshot with missing review
            // data must be replaced even when the server metadata is unchanged.
            let damaged = Connection::open(&self.snapshot).unwrap();
            damaged
                .create_collation("unicase", |a, b| a.to_lowercase().cmp(&b.to_lowercase()))
                .unwrap();
            damaged.execute("drop table revlog", []).unwrap();
            drop(damaged);
            std::fs::remove_file(self.root.join("backup.anki2")).unwrap();
            let previous_downloads = (*self.adapter.get()).downloads;
            assert!((self.firmware.anki_refresh_collection)(
                &mut self.client,
                RefreshPaths {
                    snapshot: self.snap.as_ptr(),
                    journal: self.log.as_ptr(),
                    temporary: self.staging.as_ptr(),
                    backup: self.backup.as_ptr()
                },
                &mut uploaded
            ));
            assert_eq!(uploaded, 0);
            assert_eq!((*self.adapter.get()).downloads - previous_downloads, 1);
            let repaired = Connection::open(&self.snapshot).unwrap();
            assert!(
                repaired
                    .query_row("select count(*) from revlog", [], |r| r.get::<_, i64>(0))
                    .unwrap()
                    > 0
            );
        }
    }
}

impl Roundtrip<'_> {
    pub(super) fn check_path_rejection(&mut self) {
        // A separate allocation checks path content, not just pointer identity.
        let copy = self.snap.clone();
        for staging in [std::ptr::null(), copy.as_ptr()] {
            let mut uploaded = 99;
            // SAFETY: Invalid paths are null or live C strings. All outputs are writable.
            let ok = unsafe {
                (self.firmware.anki_refresh_collection)(
                    &mut self.client,
                    RefreshPaths {
                        snapshot: self.snap.as_ptr(),
                        journal: self.log.as_ptr(),
                        temporary: staging,
                        backup: self.backup.as_ptr(),
                    },
                    &mut uploaded,
                )
            };
            assert!(!ok);
            assert_eq!(uploaded, 99);
            assert!(!self.snapshot.exists());
            assert!(!self.journal.exists());
        }
    }
}
