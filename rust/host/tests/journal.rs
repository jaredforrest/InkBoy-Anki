use inkboy_core::journal::{
    State, anki_journal_append, anki_journal_recover_tail, anki_journal_scan,
};
use std::{
    ffi::{CString, c_void},
    fs,
    os::unix::ffi::OsStrExt,
    slice,
};

unsafe extern "C" fn collect(context: *mut c_void, data: *const c_void, length: usize) -> bool {
    // SAFETY: scan returns the exclusive records vector passed by this test to each synchronous callback.
    let records = unsafe { &mut *context.cast::<Vec<Vec<u8>>>() };
    // SAFETY: The scanner supplies length readable bytes and the callback copies them before returning.
    records.push(unsafe { slice::from_raw_parts(data.cast::<u8>(), length) }.to_vec());
    true
}

#[test]
fn torn_tail_and_corruption() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("reviews.log");
    let encoded = CString::new(path.as_os_str().as_bytes()).unwrap();
    let records = [br#"{"review":1}"#, br#"{"review":2}"#];
    for record in records {
        assert_eq!(
            unsafe { anki_journal_append(encoded.as_ptr(), record.as_ptr().cast(), record.len()) },
            State::Ok
        );
    }
    let complete = fs::read(&path).unwrap();
    let first_size = 12 + records[0].len();
    for cut in first_size + 1..complete.len() {
        fs::write(&path, &complete[..cut]).unwrap();
        assert_eq!(
            unsafe { anki_journal_recover_tail(encoded.as_ptr()) },
            State::Ok
        );
        assert_eq!(fs::read(&path).unwrap(), &complete[..first_size]);
    }
    fs::write(&path, &complete).unwrap();
    let mut received: Vec<Vec<u8>> = Vec::new();
    let mut valid = 0;
    assert_eq!(
        unsafe {
            anki_journal_scan(
                encoded.as_ptr(),
                Some(collect),
                (&mut received as *mut Vec<Vec<u8>>).cast(),
                &mut valid,
            )
        },
        State::Ok
    );
    assert_eq!(received, records.map(|r| r.to_vec()));
    assert_eq!(valid, complete.len() as u64);
    let mut corrupt = complete;
    *corrupt.last_mut().unwrap() ^= 1;
    fs::write(&path, &corrupt).unwrap();
    assert_eq!(
        unsafe { anki_journal_recover_tail(encoded.as_ptr()) },
        State::Corrupt
    );
    assert_eq!(fs::read(&path).unwrap(), corrupt);
    assert_eq!(
        unsafe {
            anki_journal_append(
                encoded.as_ptr(),
                records[0].as_ptr().cast(),
                records[0].len(),
            )
        },
        State::Corrupt
    );
}
