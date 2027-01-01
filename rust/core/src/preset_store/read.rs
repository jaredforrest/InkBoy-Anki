use super::log::{log_invalid, log_reserved};
use super::{
    Buffer, CStr, DIRENT_NAME_OFFSET, Dir, ENOENT, Entry, FILE_MAX, INVALID, IO, MAX, MaybeUninit,
    NO_CARD, NOT_FOUND, OK, Path, Preset, c_char, copy_name, errno, fclose, ferror, field,
    file_path, file_valid, fopen, fread, mode_directory, mounted, opendir, preset_json_decode, ptr,
    readdir, reserved,
};

fn read_preset(
    path: &Path<192>,
    mode: u32,
    scratch: &mut Buffer<{ FILE_MAX + 1 }>,
    preset: &mut MaybeUninit<Preset>,
) -> u32 {
    // SAFETY: Path preserves a trailing zero, and the static open mode is terminated.
    let file = unsafe { fopen(path.ptr(), c"rb".as_ptr()) };
    if file.is_null() {
        return if errno() == ENOENT { NOT_FOUND } else { IO };
    }
    // SAFETY: The unique scratch allocation fits the request. Query errors before closing once.
    let (length, failed) = unsafe {
        let n = fread(scratch.0.cast(), 1, FILE_MAX + 1, file);
        let failed = ferror(file) != 0;
        fclose(file);
        (n, failed)
    };
    if failed {
        return IO;
    }
    // SAFETY: The scratch buffer includes one extra byte at FILE_MAX for this terminator.
    unsafe {
        scratch.0.add(length.min(FILE_MAX)).write(0);
    }
    // SAFETY: The initialized prefix has a trailing zero or exceeds the decoder limit, and output is writable.
    let status = unsafe { preset_json_decode(scratch.0.cast(), length, mode, preset.as_mut_ptr()) };
    if status == 0 {
        OK
    } else {
        log_invalid(path, status);
        INVALID
    }
}
pub(super) fn scan(mode: u32, mut visit: impl FnMut(&[u8], &Preset)) -> u32 {
    let Some(directory) = mode_directory(mode) else {
        return IO;
    };
    if !mounted() {
        return NO_CARD;
    }
    // SAFETY: The completed directory path is terminated and remains live through opendir.
    let dir = unsafe { opendir(directory.ptr()) };
    if dir.is_null() {
        return if errno() == ENOENT { OK } else { IO };
    }
    let dir = Dir(dir);
    let Some(mut scratch) = Buffer::new() else {
        return IO;
    };
    loop {
        // SAFETY: Dir owns this stream and the previous entry borrow has ended before advancing.
        let entry = unsafe { readdir(dir.0) };
        if entry.is_null() {
            break;
        }
        let file =
            // SAFETY: The platform dirent offset selects d_name, terminated and live until the next read.
            unsafe { CStr::from_ptr(entry.cast::<c_char>().add(DIRENT_NAME_OFFSET)) }.to_bytes();
        if !file_valid(file) {
            continue;
        }
        let Some(path) = file_path(mode, file) else {
            continue;
        };
        let mut preset = MaybeUninit::<Preset>::uninit();
        if read_preset(&path, mode, &mut scratch, &mut preset) != OK {
            continue;
        }
        // SAFETY: Only successful decoding returns OK and it writes the complete preset.
        let preset = unsafe { preset.assume_init() };
        if reserved(&preset) {
            log_reserved(&path);
            continue;
        }
        visit(file, &preset);
    }
    OK
}
fn entry_before(a: &Entry, b: &Entry) -> bool {
    let a_name = field(&a.name);
    let b_name = field(&b.name);
    let ordering = a_name
        .iter()
        .map(u8::to_ascii_lowercase)
        .cmp(b_name.iter().map(u8::to_ascii_lowercase));
    if ordering.is_eq() {
        field(&a.file) < field(&b.file)
    } else {
        ordering.is_lt()
    }
}
/// # Safety
/// Entries are writable for 16 objects and count writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn preset_store_list(mode: u32, entries: *mut Entry, count: *mut u32) -> u32 {
    if entries.is_null() || count.is_null() {
        return INVALID;
    }
    let mut total = 0usize;
    let status = scan(mode, |file, preset| {
        let candidate = Entry {
            file: copy_name(file),
            name: preset.name,
        };
        let mut at = total;
        // SAFETY: The first total slots are initialized and at is in 1..=total before subtraction.
        while at > 0 && entry_before(&candidate, unsafe { &*entries.add(at - 1) }) {
            at -= 1;
        }
        if at >= MAX {
            return;
        }
        let last = total.min(MAX - 1);
        // SAFETY: Both ranges fit MAX entries, overlap is allowed, and at points to writable storage.
        unsafe {
            ptr::copy(entries.add(at), entries.add(at + 1), last - at);
            entries.add(at).write(candidate);
        }
        total = (total + 1).min(MAX);
    });
    // SAFETY: The caller supplies writable count storage, checked for null before scanning.
    unsafe {
        count.write(if status == OK { total as u32 } else { 0 });
    }
    status
}
/// # Safety
/// File is a C string and preset writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn preset_store_load(
    mode: u32,
    file: *const c_char,
    preset: *mut Preset,
) -> u32 {
    if file.is_null() || preset.is_null() {
        return INVALID;
    }
    // SAFETY: The load caller supplies a terminated name and the null case returned above.
    let file = unsafe { CStr::from_ptr(file) }.to_bytes();
    if file.contains(&b'/') || !file_valid(file) {
        return INVALID;
    }
    let Some(path) = file_path(mode, file) else {
        return INVALID;
    };
    if !mounted() {
        return NO_CARD;
    }
    let Some(mut scratch) = Buffer::new() else {
        return IO;
    };
    // SAFETY: The caller supplies writable, properly aligned space for one possibly uninitialized preset.
    let out = unsafe { &mut *preset.cast::<MaybeUninit<Preset>>() };
    read_preset(&path, mode, &mut scratch, out)
}
