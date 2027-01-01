use super::*;

#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    name: [u8; 256],
}
impl Entry {
    fn new(name: &[u8]) -> Self {
        let mut entry = Self { name: [0; 256] };
        for (dst, src) in entry.name.iter_mut().zip(name) {
            *dst = *src;
        }
        entry
    }
    fn name(&self) -> &[u8] {
        CStr::from_bytes_until_nul(&self.name).unwrap().to_bytes()
    }
}

fn sample_card(work: &Path) -> CString {
    let card = work.join("roms");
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
    cpath(&card)
}

type Paths = unsafe extern "C" fn(*const c_char, *const Entry, *mut c_char, *mut c_char) -> bool;

fn check_paths(paths: Paths, card: &CStr, entries: &[Entry]) {
    // SAFETY: The fixture retains the loaded function, live card and entries, and separate 288-byte outputs.
    unsafe {
        let mut saves = Vec::new();
        let mut rom = [0; 288];
        let mut save = [0; 288];
        for entry in entries {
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
    }
}

fn reject_invalid_paths(paths: Paths) {
    let mut rom = [0; 288];
    let mut save = [0; 288];
    // SAFETY: Invalid names remain in bounded entries and the caller retains both path output buffers.
    unsafe {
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
    }
}

#[test]
fn game_catalog() {
    let work = tempfile::tempdir().unwrap();
    let lib = compile(work.path(), &["game_catalog.c"]);
    // SAFETY: The function types mirror the catalog ABI and scan receives the actual entry array capacity.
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
        let paths = lib.get::<Paths>(b"game_catalog_paths").unwrap();
        let card = sample_card(work.path());
        let mut entries = [Entry::new(b""); 64];
        let mut count = 0;
        let mut truncated = false;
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
        check_paths(*paths, &card, &entries[..count]);
        assert!(scan(
            card.as_ptr(),
            entries.as_mut_ptr(),
            2,
            &mut count,
            &mut truncated
        ));
        assert_eq!(count, 2);
        assert!(truncated);
        reject_invalid_paths(*paths);
        assert!(!scan(
            cpath(&work.path().join("missing")).as_ptr(),
            entries.as_mut_ptr(),
            64,
            &mut count,
            &mut truncated
        ));
    }
}
