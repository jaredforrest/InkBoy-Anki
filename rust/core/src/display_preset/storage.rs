use super::{
    ACTIVE, DEFAULTS, INVALID, MODIFIED, NAME, NOT_FOUND, Preset, VALUES, c_char, c_int, c_void,
    gray_profile_nvs_get, gray_profile_nvs_set, is_default, name_bytes, pulses, same, valid,
    valid_name,
};

unsafe extern "C" {
    fn nvs_open(namespace: *const c_char, mode: c_int, handle: *mut u32) -> c_int;
    fn nvs_close(handle: u32);
    fn nvs_get_blob(
        handle: u32,
        key: *const c_char,
        output: *mut c_void,
        size: *mut usize,
    ) -> c_int;
    fn nvs_set_blob(handle: u32, key: *const c_char, value: *const c_void, size: usize) -> c_int;
    fn nvs_get_str(handle: u32, key: *const c_char, value: *mut c_char, size: *mut usize) -> c_int;
    fn nvs_set_str(handle: u32, key: *const c_char, value: *const c_char) -> c_int;
    fn nvs_get_u8(handle: u32, key: *const c_char, value: *mut u8) -> c_int;
    fn nvs_set_u8(handle: u32, key: *const c_char, value: u8) -> c_int;
    fn nvs_commit(handle: u32) -> c_int;
}
struct Handle(u32);
impl Handle {
    fn open(mode: c_int) -> Result<Self, c_int> {
        let mut handle = 0;
        // SAFETY: The static namespace and writable handle slot live through the NVS open call.
        let status = unsafe { nvs_open(c"inkboy".as_ptr(), mode, &mut handle) };
        if status == 0 {
            Ok(Self(handle))
        } else {
            Err(status)
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: Only successful open constructs this owner and Drop releases its handle once.
        unsafe {
            nvs_close(self.0);
        }
    }
}
fn read_values(handle: u32, mode: usize) -> Result<Preset, c_int> {
    let mut preset = DEFAULTS[mode];
    if mode == 1 {
        let status =
            // SAFETY: The mode selects a static key and the preset owns a complete writable gray profile.
            unsafe { gray_profile_nvs_get(handle, VALUES[mode].as_ptr(), &mut preset.gray) };
        return if status == 0 { Ok(preset) } else { Err(status) };
    }
    let mut blob = [0u8; 3];
    let mut size = 3;
    // SAFETY: The size slot starts at the three-byte destination capacity and remains writable.
    let status = unsafe {
        nvs_get_blob(
            handle,
            VALUES[mode].as_ptr(),
            blob.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return Err(status);
    }
    if size != 3 || blob[0] != 1 || !pulses(blob[1]) || !pulses(blob[2]) {
        return Err(INVALID);
    }
    preset.black_pulses = blob[1];
    preset.white_pulses = blob[2];
    Ok(preset)
}
fn write_values(handle: u32, preset: &Preset) -> c_int {
    let mode = preset.mode as usize;
    if mode == 1 {
        // SAFETY: The complete profile and static mode key outlive the synchronous NVS write.
        return unsafe { gray_profile_nvs_set(handle, VALUES[mode].as_ptr(), &preset.gray) };
    }
    let blob = [1, preset.black_pulses, preset.white_pulses];
    // SAFETY: The driver copies exactly the initialized version and two pulse counts from blob.
    unsafe {
        nvs_set_blob(
            handle,
            VALUES[mode].as_ptr(),
            blob.as_ptr().cast(),
            blob.len(),
        )
    }
}
fn set(mode: usize, preset: Preset, flag: bool) {
    ACTIVE.with(|active| {
        active.presets[mode] = preset;
        active.modified[mode] = flag;
    });
}
fn load_mode(handle: u32, mode: usize) -> c_int {
    let mut loaded = match read_values(handle, mode) {
        Ok(p) => p,
        Err(error) => {
            set(mode, DEFAULTS[mode], false);
            return if error == NOT_FOUND { 0 } else { error };
        }
    };
    let mut name = [0; 21];
    let mut size = name.len();
    // SAFETY: The NVS size argument bounds the string read to the writable name buffer.
    if unsafe { nvs_get_str(handle, NAME[mode].as_ptr(), name.as_mut_ptr(), &mut size) } == 0
        && name_bytes(&name).is_some_and(valid_name)
    {
        loaded.name = name;
    }
    let mut flag = 0;
    // SAFETY: The selected key is terminated and flag provides one writable byte.
    let has_flag = unsafe { nvs_get_u8(handle, MODIFIED[mode].as_ptr(), &mut flag) } == 0;
    let mut modified = has_flag && flag == 1;
    if name_bytes(&loaded.name).is_some_and(is_default) && !same(&loaded, &DEFAULTS[mode]) {
        if has_flag && flag == 0 {
            loaded = DEFAULTS[mode];
        } else {
            modified = true;
        }
    }
    set(mode, loaded, modified);
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn display_preset_load_active() -> c_int {
    let handle = match Handle::open(0) {
        Ok(h) => h,
        Err(error) => {
            for (mode, &preset) in DEFAULTS.iter().enumerate() {
                set(mode, preset, false);
            }
            return if error == NOT_FOUND { 0 } else { error };
        }
    };
    let mut result = 0;
    for mode in 0..2 {
        let error = load_mode(handle.0, mode);
        if result == 0 {
            result = error;
        }
    }
    result
}
/// # Safety
/// Preset must point to an initialized object.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn display_preset_set_active(preset: *const Preset, modified: bool) -> c_int {
    // SAFETY: The caller keeps a non-null preset readable through validation and the local copy.
    let Some(preset) = (unsafe { preset.as_ref() }) else {
        return INVALID;
    };
    if !valid(preset) {
        return INVALID;
    }
    let mut stored = Preset {
        mode: preset.mode,
        name: preset.name,
        black_pulses: 0,
        white_pulses: 0,
        gray: [0; 38],
    };
    if preset.mode == 0 {
        stored.black_pulses = preset.black_pulses;
        stored.white_pulses = preset.white_pulses;
    } else {
        stored.gray = preset.gray;
    }
    let handle = match Handle::open(1) {
        Ok(h) => h,
        Err(error) => return error,
    };
    let mode = stored.mode as usize;
    let mut status = write_values(handle.0, &stored);
    if status == 0 {
        // SAFETY: The stored name was checked for an in-bounds terminator and is retained through the write.
        status = unsafe { nvs_set_str(handle.0, NAME[mode].as_ptr(), stored.name.as_ptr()) };
    }
    if status == 0 {
        // SAFETY: The owner retains its open handle through the single-byte modification flag update.
        status = unsafe { nvs_set_u8(handle.0, MODIFIED[mode].as_ptr(), u8::from(modified)) };
    }
    if status == 0 {
        // SAFETY: Commit operates on the same live handle used for all successful writes.
        status = unsafe { nvs_commit(handle.0) };
    }
    if status == 0 {
        set(mode, stored, modified);
    }
    status
}
