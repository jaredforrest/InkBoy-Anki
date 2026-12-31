#[cfg(target_arch = "xtensa")]
use super::esp_log_write;
#[cfg(not(target_arch = "xtensa"))]
use super::host_log;
use super::{
    Buffer, CStr, DIRENT_NAME_OFFSET, Dir, ENOENT, Entry, FILE_MAX, INVALID, IO, MAX, MaybeUninit,
    NO_CARD, NOT_FOUND, OK, Path, Preset, c_char, copy_name, display_preset_is_default_name, errno,
    fclose, ferror, file_path, file_valid, fopen, fread, game_storage_mount, mode_directory,
    opendir, preset_json_decode, preset_json_status_name, ptr, readdir,
};

fn log_invalid(path: *const c_char, status: u32) {
    let name = preset_json_status_name(status);
    #[cfg(target_arch = "xtensa")]
    unsafe {
        esp_log_write(
            2,
            c"presets".as_ptr(),
            c"ignoring %s: %s\n".as_ptr(),
            path,
            name,
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    unsafe {
        host_log(
            b'W' as c_char,
            c"presets".as_ptr(),
            c"ignoring %s: %s".as_ptr(),
            path,
            name,
        );
    }
}
fn log_reserved(path: *const c_char) {
    #[cfg(target_arch = "xtensa")]
    unsafe {
        esp_log_write(
            3,
            c"presets".as_ptr(),
            c"skipping %s: the name Default is reserved\n".as_ptr(),
            path,
        );
    }
    #[cfg(not(target_arch = "xtensa"))]
    unsafe {
        host_log(
            b'I' as c_char,
            c"presets".as_ptr(),
            c"skipping %s: the name Default is reserved".as_ptr(),
            path,
        );
    }
}
fn read_preset(path: &Path<192>, mode: u32, scratch: &Buffer, preset: *mut Preset) -> u32 {
    let file = unsafe { fopen(path.ptr(), c"rb".as_ptr()) };
    if file.is_null() {
        return if errno() == ENOENT { NOT_FOUND } else { IO };
    }
    let length = unsafe { fread(scratch.0.cast(), 1, FILE_MAX + 1, file) };
    let failed = unsafe { ferror(file) } != 0;
    unsafe {
        fclose(file);
    }
    if failed {
        return IO;
    }
    unsafe {
        scratch.0.add(length.min(FILE_MAX)).write(0);
    }
    let status = unsafe { preset_json_decode(scratch.0.cast(), length, mode, preset) };
    if status == 0 {
        OK
    } else {
        log_invalid(path.ptr(), status);
        INVALID
    }
}
pub(super) fn scan(mode: u32, mut visit: impl FnMut(&[u8], &Preset)) -> u32 {
    let Some(directory) = mode_directory(mode) else {
        return IO;
    };
    if unsafe { game_storage_mount() } != 0 {
        return NO_CARD;
    }
    let dir = unsafe { opendir(directory.ptr()) };
    if dir.is_null() {
        return if errno() == ENOENT { OK } else { IO };
    }
    let dir = Dir(dir);
    let Some(scratch) = Buffer::new(FILE_MAX + 1) else {
        return IO;
    };
    loop {
        let entry = unsafe { readdir(dir.0) };
        if entry.is_null() {
            break;
        }
        let file =
            unsafe { CStr::from_ptr(entry.cast::<c_char>().add(DIRENT_NAME_OFFSET)) }.to_bytes();
        if !file_valid(file) {
            continue;
        }
        let Some(path) = file_path(mode, file) else {
            continue;
        };
        let mut preset = MaybeUninit::<Preset>::uninit();
        if read_preset(&path, mode, &scratch, preset.as_mut_ptr()) != OK {
            continue;
        }
        let preset = unsafe { preset.assume_init() };
        if unsafe { display_preset_is_default_name(preset.name.as_ptr()) } {
            log_reserved(path.ptr());
            continue;
        }
        visit(file, &preset);
    }
    OK
}
fn entry_before(a: &Entry, b: &Entry) -> bool {
    let a_name = unsafe { CStr::from_ptr(a.name.as_ptr()) }.to_bytes();
    let b_name = unsafe { CStr::from_ptr(b.name.as_ptr()) }.to_bytes();
    let ordering = a_name
        .iter()
        .map(u8::to_ascii_lowercase)
        .cmp(b_name.iter().map(u8::to_ascii_lowercase));
    if ordering.is_eq() {
        unsafe {
            CStr::from_ptr(a.file.as_ptr()).to_bytes() < CStr::from_ptr(b.file.as_ptr()).to_bytes()
        }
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
        while at > 0 && entry_before(&candidate, unsafe { &*entries.add(at - 1) }) {
            at -= 1;
        }
        if at >= MAX {
            return;
        }
        let last = total.min(MAX - 1);
        unsafe {
            ptr::copy(entries.add(at), entries.add(at + 1), last - at);
            entries.add(at).write(candidate);
        }
        total = (total + 1).min(MAX);
    });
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
    let file = unsafe { CStr::from_ptr(file) }.to_bytes();
    if file.contains(&b'/') || !file_valid(file) {
        return INVALID;
    }
    let Some(path) = file_path(mode, file) else {
        return INVALID;
    };
    if unsafe { game_storage_mount() } != 0 {
        return NO_CARD;
    }
    let Some(scratch) = Buffer::new(FILE_MAX + 1) else {
        return IO;
    };
    read_preset(&path, mode, &scratch, preset)
}
