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
    unsafe { Library::new(output).unwrap() }
}
fn cpath(path: &Path) -> CString {
    CString::new(path.as_os_str().as_encoded_bytes()).unwrap()
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    name: [c_char; 256],
}
impl Entry {
    fn new(name: &[u8]) -> Self {
        let mut entry = Self { name: [0; 256] };
        for (dst, src) in entry.name.iter_mut().zip(name) {
            *dst = *src as c_char;
        }
        entry
    }
    fn name(&self) -> &[u8] {
        unsafe { CStr::from_ptr(self.name.as_ptr()) }.to_bytes()
    }
}

#[test]
fn game_catalog() {
    let work = tempfile::tempdir().unwrap();
    let lib = compile(work.path(), &["game_catalog.c"]);
    unsafe {
        let scan =
            lib.get::<unsafe extern "C" fn(
                *const c_char,
                *mut Entry,
                usize,
                *mut usize,
                *mut bool,
            ) -> bool>(b"game_catalog_scan")
                .unwrap();
        let paths=lib.get::<unsafe extern "C" fn(*const c_char,*const Entry,*mut c_char,*mut c_char)->bool>(b"game_catalog_paths").unwrap();
        let card = work.path().join("roms");
        fs::create_dir(&card).unwrap();
        for name in [
            "z.GB",
            "Big2Small.gb",
            "Big2Small.gbc",
            "a.gb",
            "ignore.sav",
            "game.gb.bak",
            ".hidden.gb",
            "._Apple.gb",
        ] {
            fs::write(card.join(name), b"test").unwrap();
        }
        fs::create_dir(card.join("folder.gb")).unwrap();
        fs::write(card.join(format!("{}.gb", "x".repeat(248))), b"test").unwrap();
        let mut entries = [Entry::new(b""); 64];
        let mut count = 0;
        let mut truncated = false;
        let card = cpath(&card);
        assert!(scan(
            card.as_ptr(),
            entries.as_mut_ptr(),
            64,
            &mut count,
            &mut truncated
        ));
        assert_eq!(
            entries[..count].iter().map(Entry::name).collect::<Vec<_>>(),
            [
                b"a.gb".as_slice(),
                b"Big2Small.gb",
                b"Big2Small.gbc",
                b"z.GB"
            ]
        );
        assert!(!truncated);
        let mut saves = Vec::new();
        let mut rom = [0; 288];
        let mut save = [0; 288];
        for entry in &entries[..count] {
            assert!(paths(
                card.as_ptr(),
                entry,
                rom.as_mut_ptr(),
                save.as_mut_ptr()
            ));
            assert!(Path::new(CStr::from_ptr(rom.as_ptr()).to_str().unwrap()).exists());
            saves.push(CStr::from_ptr(save.as_ptr()).to_bytes().to_vec());
        }
        assert_eq!(saves.iter().collect::<BTreeSet<_>>().len(), 4);
        assert!(saves[1].ends_with(b"Big2Small.sav") && saves[2].ends_with(b"Big2Small.gbc.sav"));
        assert!(scan(
            card.as_ptr(),
            entries.as_mut_ptr(),
            2,
            &mut count,
            &mut truncated
        ));
        assert_eq!(count, 2);
        assert!(truncated);
        for name in [
            b"../bad.gb".as_slice(),
            b"/bad.gb",
            b"a\\bad.gb",
            b".gb",
            b"game.sav",
            &[b'x'; 255],
        ] {
            assert!(!paths(
                c"/sdcard/roms".as_ptr(),
                &Entry::new(name),
                rom.as_mut_ptr(),
                save.as_mut_ptr()
            ));
        }
        let long = CString::new("x".repeat(280)).unwrap();
        assert!(!paths(
            long.as_ptr(),
            &Entry::new(b"long.gb"),
            rom.as_mut_ptr(),
            save.as_mut_ptr()
        ));
        assert!(!scan(
            cpath(&work.path().join("missing")).as_ptr(),
            entries.as_mut_ptr(),
            64,
            &mut count,
            &mut truncated
        ));
    }
}

#[test]
fn rom_file() {
    let work = tempfile::tempdir().unwrap();
    let lib = compile(work.path(), &["rom_file.c"]);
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
    let buffer = unsafe { guarded.as_mut_ptr().add(1) };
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

#[test]
fn state_file() {
    let work = tempfile::tempdir().unwrap();
    let lib = compile(work.path(), &["state_file.c", "save_file.c"]);
    unsafe {
        let crc = lib
            .get::<unsafe extern "C" fn(*const c_void, usize) -> u32>(b"state_file_crc32")
            .unwrap();
        let write = lib
            .get::<unsafe extern "C" fn(*const c_char, u32, u32, *const u8, usize) -> c_int>(
                b"state_file_write",
            )
            .unwrap();
        let read = lib
            .get::<unsafe extern "C" fn(*const c_char, u32, u32, *mut u8, usize) -> c_int>(
                b"state_file_read",
            )
            .unwrap();
        let rom = b"example ROM identity";
        let rom_crc = crc(rom.as_ptr().cast(), rom.len());
        let payload: Vec<u8> = (0..4097).map(|i| ((i * 37 + 11) & 0xff) as u8).collect();
        let mut output = vec![0xa5; payload.len()];
        let path = work.path().join("game.gb.state");
        let cpath_value = cpath(&path);
        let p = cpath_value.as_ptr();
        let rom_len = rom.len() as u32;
        assert_eq!(
            read(p, rom_crc, rom_len, output.as_mut_ptr(), output.len()),
            1
        );
        assert_eq!(
            write(p, rom_crc, rom_len, payload.as_ptr(), payload.len()),
            0
        );
        assert_eq!(
            read(p, rom_crc, rom_len, output.as_mut_ptr(), output.len()),
            0
        );
        assert_eq!(output, payload);
        assert_eq!(
            read(p, rom_crc ^ 1, rom_len, output.as_mut_ptr(), output.len()),
            4
        );
        assert_eq!(
            read(p, rom_crc, rom_len + 1, output.as_mut_ptr(), output.len()),
            4
        );
        assert_eq!(
            read(p, rom_crc, rom_len, output.as_mut_ptr(), output.len() - 1),
            5
        );
        // Reserve the advertised extra byte so a faulty implementation still
        // has a valid caller buffer.
        output.push(0xa5);
        assert_eq!(
            read(p, rom_crc, rom_len, output.as_mut_ptr(), output.len()),
            5
        );
        output.pop();
        let original = fs::read(&path).unwrap();
        let mut long = original.clone();
        long.push(b'x');
        let mut short = original.clone();
        short.remove(24);
        let mut version = original.clone();
        version[4] = 2;
        version[5] = 0;
        for bad in [original[..7].to_vec(), long, short, version] {
            fs::write(&path, bad).unwrap();
            assert_eq!(
                read(p, rom_crc, rom_len, output.as_mut_ptr(), output.len()),
                3
            );
            assert_eq!(output, payload);
        }
        let mut corrupt = original.clone();
        *corrupt.last_mut().unwrap() ^= 1;
        fs::write(&path, corrupt).unwrap();
        assert_eq!(
            read(p, rom_crc, rom_len, output.as_mut_ptr(), output.len()),
            3
        );
        let backup = work.path().join("game.gb.state.bak");
        fs::write(&backup, &original).unwrap();
        fs::write(&path, b"torn").unwrap();
        assert_eq!(
            read(p, rom_crc, rom_len, output.as_mut_ptr(), output.len()),
            0
        );
        assert_eq!(output, payload);
        fs::write(&path, &original).unwrap();
        fs::write(&backup, b"prior backup").unwrap();
        fs::create_dir(work.path().join("game.gb.state.tmp")).unwrap();
        let newer = vec![0x5a; payload.len()];
        assert_eq!(write(p, rom_crc, rom_len, newer.as_ptr(), newer.len()), 2);
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(fs::read(&backup).unwrap(), b"prior backup");
        assert_eq!(
            write(
                cpath(&work.path().join("no-such-dir/state")).as_ptr(),
                rom_crc,
                rom_len,
                payload.as_ptr(),
                payload.len()
            ),
            2
        );
        assert_eq!(write(p, rom_crc, rom_len, payload.as_ptr(), 0), 3);
        assert_eq!(crc(b"123456789".as_ptr().cast(), 9), 0xcbf43926);
    }
}
