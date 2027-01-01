//! Test the original storage API while the emulator remains a C dependency.
use inkboy_tools::{root, run};
use libloading::Library;
use std::{
    collections::BTreeSet,
    ffi::{CStr, CString, c_char, c_int, c_void},
    fs,
    path::Path,
    process::Command,
    ptr,
};

fn compile(work: &Path, sources: &[&str]) -> Library {
    let root = root();
    let output = work.join("storage.so");
    let cc = std::env::var_os("CC").unwrap_or_else(|| "cc".into());
    let mut command = Command::new(cc);
    command
        .args([
            "-std=c11",
            "-D_DEFAULT_SOURCE",
            "-shared",
            "-fPIC",
            "-Wall",
            "-Wextra",
            "-Werror",
        ])
        .arg(format!(
            "-I{}",
            root.join("components/esp32-gameboy/src/storage").display()
        ));
    for source in sources {
        command.arg(
            root.join("components/esp32-gameboy/src/storage")
                .join(source),
        );
    }
    run(command.arg("-o").arg(&output)).unwrap();
    // SAFETY: This library was built in a private temporary directory from the checked-in fixture sources.
    unsafe { Library::new(output).unwrap() }
}
fn cpath(path: &Path) -> CString {
    CString::new(path.as_os_str().as_encoded_bytes()).unwrap()
}

#[path = "storage/catalog.rs"]
mod catalog;
#[path = "storage/states.rs"]
mod states;
#[test]
fn rom_file() {
    let work = tempfile::tempdir().unwrap();
    let lib = compile(work.path(), &["rom_file.c"]);
    // SAFETY: The signature matches rom_file_read and the loaded library outlives all calls.
    let reader = unsafe {
        lib.get::<unsafe extern "C" fn(*const c_char, *mut u8, usize) -> c_int>(b"rom_file_read")
            .unwrap()
    };
    let rom = fs::read(root().join("roms/big2small.gb")).unwrap();
    let path = work.path().join("rom.gb");
    let cpath_value = cpath(&path);
    let mut guarded = vec![0xa5; rom.len() + 2];
    let mut oversized = rom.clone();
    oversized.push(0);
    for (content, expected) in [
        (vec![], 2),
        (rom[..rom.len() - 1].to_vec(), 2),
        (oversized, 2),
        (rom.repeat(4), 2),
        (rom.clone(), 0),
    ] {
        guarded.fill(0xa5);
        fs::write(&path, &content).unwrap();
        assert_eq!(
            unsafe { reader(cpath_value.as_ptr(), guarded.as_mut_ptr().add(1), rom.len()) },
            expected
        );
        assert_eq!(guarded[0], 0xa5);
        assert_eq!(guarded[rom.len() + 1], 0xa5);
        assert_eq!(fs::read(&path).unwrap(), content);
        if expected == 0 {
            assert_eq!(&guarded[1..rom.len() + 1], rom);
        } else {
            assert!(guarded[1..rom.len() + 1].iter().all(|b| *b == 0xa5));
        }
    }
    fs::remove_file(&path).unwrap();
    let buffer = guarded[1..].as_mut_ptr();
    // SAFETY: The buffer holds a full ROM. Null and zero cases exercise documented rejection paths.
    unsafe {
        assert_eq!(reader(cpath_value.as_ptr(), buffer, rom.len()), 1);
        assert!(!path.exists());
        assert_eq!(
            reader(
                cpath(&work.path().join("absent/rom.gb")).as_ptr(),
                buffer,
                rom.len()
            ),
            1
        );
        assert_ne!(reader(cpath(work.path()).as_ptr(), buffer, rom.len()), 0);
        assert_eq!(reader(ptr::null(), buffer, rom.len()), 3);
        assert_eq!(reader(cpath_value.as_ptr(), ptr::null_mut(), rom.len()), 3);
        assert_eq!(reader(cpath_value.as_ptr(), buffer, 0), 3);
    }
}
