use super::{
    Buffer, CStr, EEXIST, F_OK, FULL, INVALID, IO, MAX, NOT_FOUND, OK, Path, Preset, Write, access,
    c_char, copy_name, display_preset_is_default_name, display_preset_valid, errno, file_path,
    game_storage_root, mkdir, mode_directory, preset_json_encode, save_file_replace, scan,
};

fn make_directory(path: *const c_char) -> bool {
    (unsafe { mkdir(path, 0o777) == 0 }) || errno() == EEXIST
}
fn directories(mode: u32) -> bool {
    for parent in [b"/inkboy".as_slice(), b"/inkboy/presets"] {
        let mut path = Path::<192>::new();
        if path
            .append(unsafe { CStr::from_ptr(game_storage_root()) }.to_bytes())
            .is_none()
            || path.append(parent).is_none()
            || !make_directory(path.ptr())
        {
            return false;
        }
    }
    mode_directory(mode).is_some_and(|path| make_directory(path.ptr()))
}
fn write_preset(path: &Path<192>, preset: &Preset) -> u32 {
    let Some(json) = Buffer::new(2048) else {
        return IO;
    };
    let mut length = 0;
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
    let Some(source) = (unsafe { source.as_ref() }) else {
        return INVALID;
    };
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
    let Some(preset) = (unsafe { preset.as_ref() }) else {
        return INVALID;
    };
    if !unsafe { display_preset_valid(preset) }
        || unsafe { display_preset_is_default_name(preset.name.as_ptr()) }
    {
        return INVALID;
    }
    let name = unsafe { CStr::from_ptr(preset.name.as_ptr()) };
    let mut found = [0; 32];
    let status = scan(preset.mode, |file, p| {
        if unsafe { CStr::from_ptr(p.name.as_ptr()) } == name
            && (found[0] == 0 || file < unsafe { CStr::from_ptr(found.as_ptr()) }.to_bytes())
        {
            found = copy_name(file);
        }
    });
    if status != OK {
        return status;
    }
    if found[0] == 0 {
        return NOT_FOUND;
    }
    let Some(path) = file_path(
        preset.mode,
        unsafe { CStr::from_ptr(found.as_ptr()) }.to_bytes(),
    ) else {
        return IO;
    };
    write_preset(&path, preset)
}
