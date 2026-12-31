use super::{
    CStr, LocalConfig, MAX_DECKS, MaybeUninit, SNAPSHOT, Statement, access, anki_collection_open,
    anki_template_layout, c_char, c_void, calloc, free, inkboy_anki_finish, inkboy_anki_setup,
    inkboy_anki_sync_now, menu_choose, notice, ptr, review_deck, screen_failed, sqlite3_close,
    sqlite3_column_int, sqlite3_column_int64, sqlite3_column_text, strdup,
};

#[repr(C)]
struct DeckMenu {
    names: [*mut c_char; MAX_DECKS],
    items: [*const c_char; MAX_DECKS + 3],
    count: usize,
}
impl DeckMenu {
    fn clear(&mut self) {
        for i in 0..self.count {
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
        if unsafe { anki_collection_open(SNAPSHOT.as_ptr(), &mut db) } != 0 {
            return;
        }
        self.load_from(db);
        unsafe {
            sqlite3_close(db);
        }
    }
    fn load_from(&mut self, db: *mut c_void) {
        let sql = c"select d.name COLLATE BINARY,n.mid,c.ord,max(instr(n.flds,'inkboy:v1:')>0 or instr(n.flds,\
            'inkboy:v2:')>0) from decks d join cards c on c.did=d.id join notes n on n.id=c.nid where \
            c.odid=0 group by d.name COLLATE BINARY,n.mid,c.ord order by d.name COLLATE BINARY";
        let Ok(stmt) = (unsafe { Statement::prepare(db, sql, None) }) else {
            return;
        };
        while self.count < MAX_DECKS && stmt.step() == 100 {
            let i = self.count;
            let name = unsafe { sqlite3_column_text(stmt.0, 0) };
            if name.is_null() || unsafe { *name } == 0 {
                continue;
            }
            if i != 0 && unsafe { CStr::from_ptr(name) == CStr::from_ptr(self.names[i - 1]) } {
                continue;
            }
            let ordinal = unsafe { sqlite3_column_int(stmt.0, 2) } as u32;
            let legacy = ordinal == 0 && unsafe { sqlite3_column_int(stmt.0, 3) } != 0;
            let mut metadata = [0; 1024];
            if !legacy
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
            let filter = unsafe { strdup(name) };
            let label = unsafe { strdup(name) };
            if filter.is_null() || label.is_null() {
                unsafe {
                    free(filter.cast());
                    free(label.cast());
                }
                break;
            }
            let mut pos = label;
            unsafe {
                while *pos != 0 {
                    if *pos == 31 {
                        *pos = b'/' as c_char;
                    }
                    pos = pos.add(1);
                }
                if *label == 27 {
                    *label = b'?' as c_char;
                }
            }
            self.names[i] = filter;
            self.items[i + 1] = label;
            self.count += 1;
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn anki_standalone_open() {
    let mut config = MaybeUninit::<LocalConfig>::uninit();
    if !unsafe { inkboy_anki_setup(config.as_mut_ptr()) } {
        return;
    }
    let mut config = unsafe { config.assume_init() };
    let raw = unsafe { calloc(1, core::mem::size_of::<DeckMenu>()) }.cast::<DeckMenu>();
    if raw.is_null() {
        notice(c"ANKI MEMORY ERROR", c"TRY AGAIN", c"");
    } else {
        let menu = unsafe { &mut *raw };
        let mut selected = 0;
        menu.load();
        while !screen_failed() {
            let sync_index = menu.count + 1;
            menu.items[0] = c"REVIEW ALL".as_ptr();
            menu.items[sync_index] = c"SYNC NOW".as_ptr();
            menu.items[sync_index + 1] = c"\x1bBACK".as_ptr();
            let choice = unsafe {
                menu_choose(
                    c"ANKI".as_ptr(),
                    c"OFFLINE REVIEW".as_ptr(),
                    menu.items.as_ptr(),
                    (sync_index + 2) as u32,
                    &mut selected,
                    ptr::null_mut(),
                )
            };
            if choice < 0 || choice as usize > sync_index {
                break;
            }
            if choice as usize == sync_index {
                menu.clear();
                inkboy_anki_sync_now(&config, true);
                menu.load();
                selected = (menu.count + 1) as u32;
                continue;
            }
            if unsafe { access(SNAPSHOT.as_ptr(), crate::target_abi::posix::F_OK) } != 0 {
                notice(
                    c"NO COLLECTION",
                    c"SYNC ON WIFI FIRST",
                    c"THEN REVIEW OFFLINE",
                );
            } else {
                review_deck(if choice == 0 {
                    c"".as_ptr()
                } else {
                    menu.names[choice as usize - 1]
                });
            }
        }
        menu.clear();
        unsafe {
            free(raw.cast());
        }
    }
    inkboy_anki_finish(&mut config);
}
