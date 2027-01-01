use super::{
    Buffer, EEXIST, F_OK, FULL, INVALID, IO, MAX, NOT_FOUND, OK, Path, Preset, Write, access,
    copy_name, display_preset_valid, errno, field, file_path, mkdir, mode_directory,
    preset_json_encode, reserved, save_file_replace, scan, storage_root,
};

fn make_directory(path: &Path<192>) -> bool {
    // SAFETY: The completed Path includes the trailing nul expected by mkdir.
    (unsafe { mkdir(path.ptr(), 0o777) == 0 }) || errno() == EEXIST
}
fn directories(mode: u32) -> bool {
    for parent in [b"/inkboy".as_slice(), b"/inkboy/presets"] {
        let mut path = Path::<192>::new();
        if path.append(storage_root()).is_none()
            || path.append(parent).is_none()
            || !make_directory(&path)
        {
            return false;
        }
    }
    mode_directory(mode).is_some_and(|path| make_directory(&path))
}
fn write_preset(path: &Path<192>, preset: &Preset) -> u32 {
    let Some(json) = Buffer::<2048>::new() else {
        return IO;
    };
    let mut length = 0;
    // SAFETY: The encoder writes up to 2048 bytes and replacement consumes the encoded length synchronously.
    if unsafe {
        preset_json_encode(preset, json.0, 2048, &mut length)
            && save_file_replace(path.ptr(), json.0, length)
    } {
        OK
    } else {
        IO
    }
}
/// # Safety
/// Source must be initialized and saved writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn preset_store_save_new(source: *const Preset, saved: *mut Preset) -> u32 {
    // SAFETY: The caller guarantees an initialized preset for any non-null source.
    let Some(source) = (unsafe { source.as_ref() }) else {
        return INVALID;
    };
    // SAFETY: The borrowed source stays initialized through validation.
    if saved.is_null() || !unsafe { display_preset_valid(source) } {
        return INVALID;
    }
    let mut count = 0;
    let status = scan(source.mode, |_, _| count += 1);
    if status != OK {
        return status;
    }
    if count >= MAX {
        return FULL;
    }
    if !directories(source.mode) {
        return IO;
    }
    for number in 1..=999 {
        let mut file = Path::<32>::new();
        if write!(file, "user-{number}.json").is_err() {
            return IO;
        }
        let Some(path) = file_path(source.mode, &file.bytes[..file.used]) else {
            return IO;
        };
        // SAFETY: The bounded generated path is terminated and F_OK only checks its existence.
        if unsafe { access(path.ptr(), F_OK) } == 0 {
            continue;
        }
        let mut name = Path::<21>::new();
        if write!(name, "User {number}").is_err() {
            return IO;
        }
        let mut named = *source;
        named.name = copy_name(&name.bytes[..name.used]);
        let status = write_preset(&path, &named);
        if status == OK {
            // SAFETY: The caller supplied writable storage and the source borrow has ended.
            unsafe {
                saved.write(named);
            }
        }
        return status;
    }
    FULL
}
/// # Safety
/// Preset must be initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn preset_store_overwrite(preset: *const Preset) -> u32 {
    // SAFETY: A non-null preset remains initialized and readable during lookup and replacement.
    let Some(preset) = (unsafe { preset.as_ref() }) else {
        return INVALID;
    };
    // SAFETY: The caller lends a complete preset and validation checks its name before use.
    if !unsafe { display_preset_valid(preset) } || reserved(preset) {
        return INVALID;
    }
    let name = field(&preset.name);
    let mut found = [0; 32];
    let status = scan(preset.mode, |file, p| {
        if field(&p.name) == name && (found[0] == 0 || file < field(&found)) {
            found = copy_name(file);
        }
    });
    if status != OK {
        return status;
    }
    if found[0] == 0 {
        return NOT_FOUND;
    }
    let Some(path) = file_path(preset.mode, field(&found)) else {
        return IO;
    };
    write_preset(&path, preset)
}
