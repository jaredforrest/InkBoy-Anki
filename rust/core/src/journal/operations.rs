use super::{
    ENOENT, File, HEADER_SIZE, MAGIC, MAX_RECORD, O_WRONLY, Offset, State, Visitor, c_char, c_void,
    close, crc32, errno, fopen, fsync, ftruncate, open, ptr, scan_file, slice,
};

/// # Safety
/// Path must point to a C string, valid_bytes must be writable, and visitor must obey its callback contract.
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
    unsafe { valid_bytes.write(0) };
    let raw = unsafe { fopen(path, c"rb".as_ptr()) };
    if raw.is_null() {
        return if errno() == ENOENT {
            State::Ok
        } else {
            State::Io
        };
    }
    let file = File(raw);
    let state = scan_file(&file, visit, context, unsafe { &mut *valid_bytes });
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
    let state = unsafe { anki_journal_scan(path, None, ptr::null_mut(), &mut valid) };
    if state != State::TornTail {
        return state;
    }
    let Ok(length) = Offset::try_from(valid) else {
        return State::Io;
    };
    let fd = unsafe { open(path, O_WRONLY) };
    if fd < 0 {
        return State::Io;
    }
    let ok = unsafe { ftruncate(fd, length) == 0 && fsync(fd) == 0 };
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
    let state = unsafe { anki_journal_scan(path, None, ptr::null_mut(), &mut valid) };
    if state != State::Ok {
        return state;
    }
    let raw = unsafe { fopen(path, c"ab".as_ptr()) };
    if raw.is_null() {
        return State::Io;
    }
    let file = File(raw);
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
