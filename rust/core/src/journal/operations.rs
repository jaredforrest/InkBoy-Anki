use super::{
    ENOENT, File, HEADER_SIZE, MAGIC, MAX_RECORD, O_WRONLY, Offset, State, Visitor, c_char, c_void,
    close, crc32, errno, fopen, fsync, ftruncate, open, ptr, scan_file, slice,
};

/// # Safety
/// Path must be terminated and valid_bytes writable. The visitor borrows each record until returning.
/// Its context must remain valid and disjoint from valid_bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_journal_scan(
    path: *const c_char,
    visit: Option<Visitor>,
    context: *mut c_void,
    valid_bytes: *mut u64,
) -> State {
    if path.is_null() || valid_bytes.is_null() {
        return State::Io;
    }
    // SAFETY: The caller lends an exclusive writable byte count, checked for null above.
    unsafe { valid_bytes.write(0) };
    // SAFETY: The path and static read mode are terminated through the open call.
    let raw = unsafe { fopen(path, c"rb".as_ptr()) };
    if raw.is_null() {
        return if errno() == ENOENT {
            State::Ok
        } else {
            State::Io
        };
    }
    let file = File(raw);
    // SAFETY: The caller supplies valid visitor context and exclusive count storage through scan.
    let state = unsafe { scan_file(&file, visit, context, &mut *valid_bytes) };
    if !file.close() && state == State::Ok {
        State::Io
    } else {
        state
    }
}

/// # Safety
/// Non-null path must point to a C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_journal_recover_tail(path: *const c_char) -> State {
    let mut valid = 0;
    // SAFETY: The caller retains the path and this scan uses a local count with no visitor.
    let state = unsafe { anki_journal_scan(path, None, ptr::null_mut(), &mut valid) };
    if state != State::TornTail {
        return state;
    }
    let Ok(length) = Offset::try_from(valid) else {
        return State::Io;
    };
    // SAFETY: TornTail required opening the terminated path and O_WRONLY needs no creation mode.
    let fd = unsafe { open(path, O_WRONLY) };
    if fd < 0 {
        return State::Io;
    }
    // SAFETY: The checked descriptor is exclusively owned and length is a representable record boundary.
    let ok = unsafe { ftruncate(fd, length) == 0 && fsync(fd) == 0 };
    // SAFETY: Close the one open recovery descriptor even after failed truncation or sync.
    if unsafe { close(fd) } == 0 && ok {
        State::Ok
    } else {
        State::Io
    }
}

/// # Safety
/// Path must be a C string and record must reference length readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_journal_append(
    path: *const c_char,
    record: *const c_void,
    length: usize,
) -> State {
    if path.is_null() || record.is_null() || !(1..=MAX_RECORD).contains(&length) {
        return State::Io;
    }
    let mut valid = 0;
    // SAFETY: The caller lends a terminated path and the local count lives through this visitor-free scan.
    let state = unsafe { anki_journal_scan(path, None, ptr::null_mut(), &mut valid) };
    if state != State::Ok {
        return state;
    }
    // SAFETY: The caller retains the path through opening this single append stream.
    let raw = unsafe { fopen(path, c"ab".as_ptr()) };
    if raw.is_null() {
        return State::Io;
    }
    let file = File(raw);
    // SAFETY: The record contract covers the checked nonzero length, bounded by MAX_RECORD.
    let data = unsafe { slice::from_raw_parts(record.cast::<u8>(), length) };
    let mut header = [0; HEADER_SIZE];
    header[..4].copy_from_slice(&MAGIC);
    header[4..8].copy_from_slice(&(length as u32).to_le_bytes());
    header[8..12].copy_from_slice(&crc32(data).to_le_bytes());
    let ok = file.write(&header) && file.write(data) && file.sync();
    if file.close() && ok {
        State::Ok
    } else {
        State::Io
    }
}
