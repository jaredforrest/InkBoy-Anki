use super::{
    CStr, LocalConfig, MAX_DECKS, MaybeUninit, SNAPSHOT, Statement, access, anki_collection_open,
    anki_template_layout, c_char, c_void, calloc, free, inkboy_anki_finish, inkboy_anki_setup,
    inkboy_anki_sync_now, menu_select_rows, notice, ptr, review_deck, screen_failed, sqlite3_close,
    sqlite3_column_int, sqlite3_column_int64, sqlite3_column_text, strdup,
};

#[repr(C)]
struct DeckMenu {
    names: [*mut c_char; MAX_DECKS],
    items: [*const c_char; MAX_DECKS + 3],
    count: usize,
}
impl DeckMenu {
    fn run(&mut self, config: &LocalConfig) {
        let mut selected = 0;
        self.load();
        while !screen_failed() {
            let sync_index = self.count + 1;
            self.items[0] = c"REVIEW ALL".as_ptr();
            self.items[sync_index] = c"SYNC NOW".as_ptr();
            self.items[sync_index + 1] = c"\x1bBACK".as_ptr();
            // SAFETY: count is bounded by MAX_DECKS. The three extra slots contain
            // literal actions and every intervening row has a live duplicated label.
            let choice = unsafe {
                menu_select_rows(
                    c"ANKI".as_ptr(),
                    c"OFFLINE REVIEW".as_ptr(),
                    crate::menu_transfer::MenuRows::prefix(
                        self.items.as_ptr(),
                        (sync_index + 2) as u32,
                    ),
                    &mut selected,
                    ptr::null_mut(),
                )
            };
            if choice < 0 || choice as usize > sync_index {
                break;
            }
            if choice as usize == sync_index {
                self.clear();
                inkboy_anki_sync_now(config, true);
                self.load();
                selected = (self.count + 1) as u32;
                continue;
            }
            // SAFETY: the snapshot path is a static C string and F_OK only tests existence.
            if unsafe { access(SNAPSHOT.as_ptr(), crate::target_abi::posix::F_OK) } != 0 {
                notice(
                    c"NO COLLECTION",
                    c"SYNC ON WIFI FIRST",
                    c"THEN REVIEW OFFLINE",
                );
            } else {
                review_deck(if choice == 0 {
                    c""
                } else {
                    // SAFETY: choices 1..=count correspond to terminated
                    // filters owned by this menu until review returns.
                    unsafe { CStr::from_ptr(self.names[choice as usize - 1]) }
                });
            }
        }
        self.clear();
    }
    fn clear(&mut self) {
        for i in 0..self.count {
            // SAFETY: count advances only for complete strdup pairs. Menu actions lie outside those slots.
            unsafe {
                free(self.names[i].cast());
                free(self.items[i + 1].cast_mut().cast());
            }
        }
        self.count = 0;
        self.names.fill(ptr::null_mut());
        self.items.fill(ptr::null());
    }
    fn load(&mut self) {
        let mut db = ptr::null_mut();
        // SAFETY: the snapshot path is static and db is an independent writable handle slot.
        if unsafe { anki_collection_open(SNAPSHOT.as_ptr(), &mut db) } != 0 {
            return;
        }
        // SAFETY: open succeeded and this menu owns the connection until close.
        unsafe { self.load_from(db) };
        // SAFETY: load_from has dropped its statement. The menu owns copies of all retained text.
        unsafe {
            sqlite3_close(db);
        }
    }
    unsafe fn load_from(&mut self, db: *mut c_void) {
        let sql = c"select d.name COLLATE BINARY,n.mid,c.ord,max(instr(n.flds,'inkboy:v1:')>0 or instr(n.flds,\
            'inkboy:v2:')>0) from decks d join cards c on c.did=d.id join notes n on n.id=c.nid where \
            c.odid=0 group by d.name COLLATE BINARY,n.mid,c.ord order by d.name COLLATE BINARY";
        // SAFETY: the open snapshot outlives this statement. The static query has no bound parameters.
        let Ok(stmt) = (unsafe { Statement::prepare(db, sql, None) }) else {
            return;
        };
        while self.count < MAX_DECKS && stmt.step() == 100 {
            let i = self.count;
            // SAFETY: step returned SQLITE_ROW for a four-column SELECT starting with the deck name.
            let name = unsafe { sqlite3_column_text(stmt.0, 0) };
            if name.is_null() {
                continue;
            }
            // SAFETY: the text in column zero remains terminated and readable until
            // the next step. Other calls below never convert that same column.
            let name = unsafe { CStr::from_ptr(name) };
            if name.to_bytes().is_empty() {
                continue;
            }
            // SAFETY: the prior filter is a live terminated strdup until clear releases it.
            if i != 0 && unsafe { name == CStr::from_ptr(self.names[i - 1]) } {
                continue;
            }
            // SAFETY: column two is the card ordinal in the current row.
            let ordinal = unsafe { sqlite3_column_int(stmt.0, 2) } as u32;
            // SAFETY: the fourth result is the aggregate legacy marker, read before stepping again.
            let legacy = ordinal == 0 && unsafe { sqlite3_column_int(stmt.0, 3) } != 0;
            let mut metadata = [0; 1024];
            if !legacy
                // SAFETY: column one holds the model id and the independent layout query
                // receives its full 1024-byte metadata buffer on the same open connection.
                && !unsafe {
                    anki_template_layout(
                        db,
                        sqlite3_column_int64(stmt.0, 1),
                        ordinal,
                        true,
                        metadata.as_mut_ptr(),
                    )
                }
            {
                continue;
            }
            let Some((filter, label)) = copy_labels(name) else {
                break;
            };
            self.names[i] = filter;
            self.items[i + 1] = label;
            self.count += 1;
        }
    }
}
fn copy_labels(name: &CStr) -> Option<(*mut c_char, *mut c_char)> {
    // SAFETY: strdup copies the borrowed terminated string into two independent allocations.
    let (filter, label) = unsafe { (strdup(name.as_ptr()), strdup(name.as_ptr())) };
    if filter.is_null() || label.is_null() {
        // SAFETY: each pointer is null or a fresh allocation not yet handed to DeckMenu.
        unsafe {
            free(filter.cast());
            free(label.cast());
        }
        return None;
    }
    // SAFETY: the second duplicate is exclusive. Exclude the terminator from the editable range.
    let bytes =
        unsafe { core::slice::from_raw_parts_mut(label.cast::<u8>(), name.to_bytes().len()) };
    for byte in bytes.iter_mut() {
        if *byte == 31 {
            *byte = b'/';
        }
    }
    if let Some(first @ 27) = bytes.first_mut() {
        *first = b'?';
    }
    Some((filter, label))
}
#[unsafe(no_mangle)]
pub extern "C" fn anki_standalone_open() {
    let mut config = MaybeUninit::<LocalConfig>::uninit();
    // SAFETY: MaybeUninit reserves one aligned writable LocalConfig for setup.
    if !unsafe { inkboy_anki_setup(config.as_mut_ptr()) } {
        return;
    }
    // SAFETY: setup returns true only after read_config initialized every field.
    let config = unsafe { config.assume_init_mut() };
    // SAFETY: request one complete menu. calloc aligns it and zeros all raw pointers and the count.
    let raw = unsafe { calloc(1, core::mem::size_of::<DeckMenu>()) }.cast::<DeckMenu>();
    if raw.is_null() {
        notice(c"ANKI MEMORY ERROR", c"TRY AGAIN", c"");
    } else {
        // SAFETY: the checked allocation has no other owner. Null slots and a zero count form an empty menu.
        let menu = unsafe { &mut *raw };
        menu.run(config);
        // SAFETY: clear released the label pairs. The final menu borrow ended before freeing its base.
        unsafe {
            free(raw.cast());
        }
    }
    inkboy_anki_finish(config);
}
