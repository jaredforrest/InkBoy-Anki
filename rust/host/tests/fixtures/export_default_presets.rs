use inkboy_core::{display_preset::display_preset_default, preset_json::preset_json_encode};
use std::{
    ffi::{CStr, c_char},
    fs,
    path::Path,
};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    assert_eq!(argc, 2);
    // SAFETY: The host argument count ensures a terminated output directory name.
    let directory = Path::new(unsafe { CStr::from_ptr(*argv.add(1)) }.to_str().unwrap());
    for (mode, name) in [(0, "dithered"), (1, "grayscale")] {
        let folder = directory.join(name);
        fs::create_dir_all(&folder).unwrap();
        let mut json = [0; 2048];
        let mut length = 0;
        let preset = display_preset_default(mode);
        assert!(!preset.is_null());
        assert!(unsafe { preset_json_encode(preset, json.as_mut_ptr(), json.len(), &mut length) });
        fs::write(folder.join("default.json"), &json[..length]).unwrap();
    }
    0
}
