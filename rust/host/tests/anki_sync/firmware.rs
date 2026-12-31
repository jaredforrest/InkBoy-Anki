use super::*;
pub(super) struct Firmware<'a> {
    pub(super) anki_sync_download:
        libloading::Symbol<'a, unsafe extern "C" fn(*mut Client, *const c_char) -> bool>,
    pub(super) anki_sync_confirm:
        libloading::Symbol<'a, unsafe extern "C" fn(*const c_char, *const c_char) -> bool>,
    pub(super) anki_sync_push: libloading::Symbol<
        'a,
        unsafe extern "C" fn(*mut Client, *const c_char, *const c_char, *mut u32) -> bool,
    >,
    pub(super) anki_sync_recover_snapshot:
        libloading::Symbol<'a, unsafe extern "C" fn(*const c_char, *const c_char) -> bool>,
    pub(super) anki_sync_refresh: libloading::Symbol<
        'a,
        unsafe extern "C" fn(
            *mut Client,
            *const c_char,
            *const c_char,
            *const c_char,
            *const c_char,
            *mut u32,
        ) -> bool,
    >,
    pub(super) anki_study_open: libloading::Symbol<
        'a,
        unsafe extern "C" fn(*mut Session, *const c_char, *const c_char, i64, c_int) -> c_int,
    >,
    pub(super) anki_study_next: libloading::Symbol<
        'a,
        unsafe extern "C" fn(*mut Session, *const c_char, *mut Card, *mut DeckConfig) -> c_int,
    >,
    pub(super) anki_study_grade: libloading::Symbol<
        'a,
        unsafe extern "C" fn(
            *mut Session,
            *const c_char,
            *mut Card,
            *const DeckConfig,
            i64,
            u32,
            u32,
        ) -> bool,
    >,
    pub(super) anki_study_close: libloading::Symbol<'a, unsafe extern "C" fn(*mut Session)>,
    pub(super) anki_card_clear: libloading::Symbol<'a, unsafe extern "C" fn(*mut Card)>,
    pub(super) anki_collection_open:
        libloading::Symbol<'a, unsafe extern "C" fn(*const c_char, *mut *mut c_void) -> c_int>,
    pub(super) anki_collection_card:
        libloading::Symbol<'a, unsafe extern "C" fn(*mut c_void, i64, *mut Card) -> c_int>,
    pub(super) sqlite3_close: libloading::Symbol<'a, unsafe extern "C" fn(*mut c_void) -> c_int>,
    pub(super) anki_deck_config_read:
        libloading::Symbol<'a, unsafe extern "C" fn(*mut c_void, i64, *mut DeckConfig) -> c_int>,
    pub(super) anki_wire_request: libloading::Symbol<
        'a,
        unsafe extern "C" fn(
            *const Transport,
            *const c_char,
            *const c_char,
            *const c_char,
            usize,
            usize,
            unsafe extern "C" fn(*mut c_void, *const c_void, usize) -> bool,
            *mut c_void,
        ) -> bool,
    >,
}
impl<'a> Firmware<'a> {
    pub(super) unsafe fn load(lib: &'a Library) -> Self {
        // SAFETY: The C ABI signatures mirror the linked firmware and Self retains the library lifetime.
        unsafe {
            Self {
                anki_sync_download: lib.get(c"anki_sync_download".to_bytes_with_nul()).unwrap(),
                anki_sync_confirm: lib.get(c"anki_sync_confirm".to_bytes_with_nul()).unwrap(),
                anki_sync_push: lib.get(c"anki_sync_push".to_bytes_with_nul()).unwrap(),
                anki_sync_recover_snapshot: lib
                    .get(c"anki_sync_recover_snapshot".to_bytes_with_nul())
                    .unwrap(),
                anki_sync_refresh: lib.get(c"anki_sync_refresh".to_bytes_with_nul()).unwrap(),
                anki_study_open: lib.get(c"anki_study_open".to_bytes_with_nul()).unwrap(),
                anki_study_next: lib.get(c"anki_study_next".to_bytes_with_nul()).unwrap(),
                anki_study_grade: lib.get(c"anki_study_grade".to_bytes_with_nul()).unwrap(),
                anki_study_close: lib.get(c"anki_study_close".to_bytes_with_nul()).unwrap(),
                anki_card_clear: lib.get(c"anki_card_clear".to_bytes_with_nul()).unwrap(),
                anki_collection_open: lib
                    .get(c"anki_collection_open".to_bytes_with_nul())
                    .unwrap(),
                anki_collection_card: lib
                    .get(c"anki_collection_card".to_bytes_with_nul())
                    .unwrap(),
                sqlite3_close: lib.get(c"sqlite3_close".to_bytes_with_nul()).unwrap(),
                anki_deck_config_read: lib
                    .get(c"anki_deck_config_read".to_bytes_with_nul())
                    .unwrap(),
                anki_wire_request: lib.get(c"anki_wire_request".to_bytes_with_nul()).unwrap(),
            }
        }
    }
}
