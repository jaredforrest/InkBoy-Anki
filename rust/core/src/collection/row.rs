use super::{
    CStr, Card, SQLITE_DONE, SQLITE_MISUSE, SQLITE_NOMEM, SQLITE_NOTFOUND, SQLITE_OK, SQLITE_ROW,
    anki_template_layout, c_char, c_int, c_void, free, malloc, ptr, sqlite3_bind_int64,
    sqlite3_column_bytes, sqlite3_column_int, sqlite3_column_int64, sqlite3_column_text,
    sqlite3_finalize, sqlite3_prepare_v2, sqlite3_step,
};

unsafe fn copy_text(stmt: *mut c_void, column: c_int) -> *mut c_char {
    // SAFETY: The current row has this text column and the length check bounds the new allocation and terminator.
    unsafe {
        let text = sqlite3_column_text(stmt, column);
        let bytes = sqlite3_column_bytes(stmt, column);
        if text.is_null() || !(0..=1024 * 1024).contains(&bytes) {
            return ptr::null_mut();
        }
        let copy: *mut c_char = malloc(bytes as usize + 1).cast();
        if !copy.is_null() {
            ptr::copy_nonoverlapping(text, copy, bytes as usize);
            copy.add(bytes as usize).write(0);
        }
        copy
    }
}

/// # Safety
/// A non-null card must be initialized with C-allocated fields or null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_card_clear(card: *mut Card) {
    if card.is_null() {
        return;
    }
    // SAFETY: The caller transfers three independently allocated fields or null and retains writable card storage.
    unsafe {
        free((*card).deck_name.cast());
        free((*card).data.cast());
        free((*card).fields.cast());
        ptr::write_bytes(card, 0, 1);
    }
}

unsafe fn read_row(stmt: *mut c_void, card: &mut Card) -> c_int {
    // SAFETY: The successful row uses the 21-column query below and each string is copied before advancing.
    unsafe {
        card.id = sqlite3_column_int64(stmt, 0);
        card.note_id = sqlite3_column_int64(stmt, 1);
        card.deck_id = sqlite3_column_int64(stmt, 2);
        card.ordinal = sqlite3_column_int(stmt, 3);
        card.kind = sqlite3_column_int(stmt, 4);
        card.queue = sqlite3_column_int(stmt, 5);
        card.due = sqlite3_column_int(stmt, 6);
        card.interval = sqlite3_column_int(stmt, 7);
        card.factor = sqlite3_column_int(stmt, 8);
        card.reps = sqlite3_column_int(stmt, 9);
        card.lapses = sqlite3_column_int(stmt, 10);
        card.remaining = sqlite3_column_int(stmt, 11);
        card.data = copy_text(stmt, 12);
        card.fields = copy_text(stmt, 13);
        card.deck_name = copy_text(stmt, 14);
        card.modified = sqlite3_column_int64(stmt, 15);
        card.original_deck_id = sqlite3_column_int64(stmt, 16);
        card.usn = sqlite3_column_int(stmt, 17);
        card.original_due = sqlite3_column_int(stmt, 18);
        card.flags = sqlite3_column_int(stmt, 19);
        if card.data.is_null() || card.fields.is_null() || card.deck_name.is_null() {
            SQLITE_NOMEM
        } else {
            SQLITE_OK
        }
    }
}
/// # Safety
/// Database must be an open SQLite connection; card must point to writable storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_collection_card(
    db: *mut c_void,
    card_id: i64,
    card: *mut Card,
) -> c_int {
    if db.is_null() || card.is_null() {
        return SQLITE_MISUSE;
    }
    // SAFETY: An open database and writable card are supplied, with the row consumed before finalizing its statement.
    unsafe {
        ptr::write_bytes(card, 0, 1);
        let card = &mut *card;
        let mut stmt = ptr::null_mut();
        let sql = c"select c.id,c.nid,c.did,c.ord,c.type,c.queue,c.due,c.ivl,c.factor,c.reps,c.lapses,c.left,\
            c.data,n.flds,d.name,c.mod,c.odid,c.usn,c.odue,c.flags,n.mid from cards c join notes n on \
            n.id=c.nid join decks d on d.id=c.did where c.id=?";
        let mut result = sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut stmt, ptr::null_mut());
        if result == SQLITE_OK {
            result = sqlite3_bind_int64(stmt, 1, card_id);
        }
        if result == SQLITE_OK {
            result = sqlite3_step(stmt);
        }
        if result == SQLITE_ROW {
            result = read_row(stmt, card);
            if result == SQLITE_OK {
                let fields = CStr::from_ptr(card.fields).to_bytes();
                let legacy = card.ordinal == 0
                    && fields
                        .windows(10)
                        .any(|s| matches!(s, b"inkboy:v1:" | b"inkboy:v2:"));
                anki_template_layout(
                    db,
                    sqlite3_column_int64(stmt, 20),
                    card.ordinal as u32,
                    !legacy,
                    card.layout.as_mut_ptr(),
                );
            }
        } else if result == SQLITE_DONE {
            result = SQLITE_NOTFOUND;
        }
        sqlite3_finalize(stmt);
        if result != SQLITE_OK {
            anki_card_clear(card);
        }
        result
    }
}
