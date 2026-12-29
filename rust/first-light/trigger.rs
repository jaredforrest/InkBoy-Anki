//! Ignore line endings, lowercase input, read errors and timeouts.
//! Read the reset cause only after an explicit trigger.
pub fn authorized(
    mut read: impl FnMut() -> Option<u8>,
    mut status: impl FnMut(),
    reset: impl FnOnce() -> usize,
    faults: &[usize; 5],
) -> bool {
    loop {
        match read() {
            Some(b'?') => status(),
            Some(b'P') => return !faults.contains(&reset()),
            _ => {}
        }
    }
}

#[test]
fn only_first_uppercase_trigger_counts_and_all_faults_block() {
    let faults = [4, 5, 6, 7, 9];
    for reset in [1, 4, 5, 6, 7, 9] {
        let mut input = [
            None,
            Some(b'p'),
            Some(b'?'),
            Some(b'\r'),
            Some(b'P'),
            Some(b'P'),
        ]
        .into_iter();
        let mut queries = 0;
        let permitted = authorized(|| input.next().unwrap(), || queries += 1, || reset, &faults);
        assert_eq!(queries, 1);
        assert_eq!(input.len(), 1);
        assert_eq!(permitted, reset == 1);
    }
}
