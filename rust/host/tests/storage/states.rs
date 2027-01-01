use super::*;

type Read = unsafe extern "C" fn(*const c_char, u32, u32, *mut u8, usize) -> c_int;
type Write = unsafe extern "C" fn(*const c_char, u32, u32, *const u8, usize) -> c_int;

struct StateFile<'a> {
    path: &'a Path,
    p: &'a CStr,
    read: Read,
    write: Write,
    rom_crc: u32,
    rom_len: u32,
    payload: &'a [u8],
    output: Vec<u8>,
}

impl StateFile<'_> {
    fn read_current(&mut self) -> c_int {
        // SAFETY: The fixture pins the encoded path, library and writable destination through the call.
        unsafe {
            (self.read)(
                self.p.as_ptr(),
                self.rom_crc,
                self.rom_len,
                self.output.as_mut_ptr(),
                self.output.len(),
            )
        }
    }
    fn round_trip(&mut self) {
        // SAFETY: The state ABI reads the supplied slice for the declared length while its path remains live.
        unsafe {
            assert_eq!(self.read_current(), 1);
            assert_eq!(
                (self.write)(
                    self.p.as_ptr(),
                    self.rom_crc,
                    self.rom_len,
                    self.payload.as_ptr(),
                    self.payload.len()
                ),
                0
            );
            assert_eq!(self.read_current(), 0);
            assert_eq!(self.output, self.payload);
            assert_eq!(
                (self.read)(
                    self.p.as_ptr(),
                    self.rom_crc ^ 1,
                    self.rom_len,
                    self.output.as_mut_ptr(),
                    self.output.len()
                ),
                4
            );
            assert_eq!(
                (self.read)(
                    self.p.as_ptr(),
                    self.rom_crc,
                    self.rom_len + 1,
                    self.output.as_mut_ptr(),
                    self.output.len()
                ),
                4
            );
            assert_eq!(
                (self.read)(
                    self.p.as_ptr(),
                    self.rom_crc,
                    self.rom_len,
                    self.output.as_mut_ptr(),
                    self.output.len() - 1
                ),
                5
            );
            // Reserve the advertised extra byte so a faulty implementation still
            // has a valid caller buffer.
            self.output.push(0xa5);
            assert_eq!(self.read_current(), 5);
            self.output.pop();
        }
    }
    fn reject_corruption(&mut self, original: &[u8]) {
        let mut long = original.to_vec();
        long.push(b'x');
        let mut short = original.to_vec();
        short.remove(24);
        let mut version = original.to_vec();
        version[4] = 2;
        version[5] = 0;
        for bad in [original[..7].to_vec(), long, short, version] {
            fs::write(self.path, bad).unwrap();
            assert_eq!(self.read_current(), 3);
            assert_eq!(self.output, self.payload);
        }
        let mut corrupt = original.to_vec();
        *corrupt.last_mut().unwrap() ^= 1;
        fs::write(self.path, corrupt).unwrap();
        assert_eq!(self.read_current(), 3);
    }
    fn recover_backup(&mut self, work: &Path, original: &[u8]) {
        // SAFETY: The fixture keeps the loaded functions and state buffers live across backup recovery calls.
        unsafe {
            let backup = work.join("game.gb.state.bak");
            fs::write(&backup, &original).unwrap();
            fs::write(self.path, b"torn").unwrap();
            assert_eq!(self.read_current(), 0);
            assert_eq!(self.output, self.payload);
            fs::write(self.path, &original).unwrap();
            fs::write(&backup, b"prior backup").unwrap();
            fs::create_dir(work.join("game.gb.state.tmp")).unwrap();
            let newer = vec![0x5a; self.payload.len()];
            assert_eq!(
                (self.write)(
                    self.p.as_ptr(),
                    self.rom_crc,
                    self.rom_len,
                    newer.as_ptr(),
                    newer.len()
                ),
                2
            );
            assert_eq!(fs::read(self.path).unwrap(), original);
            assert_eq!(fs::read(&backup).unwrap(), b"prior backup");
            assert_eq!(
                (self.write)(
                    cpath(&work.join("no-such-dir/state")).as_ptr(),
                    self.rom_crc,
                    self.rom_len,
                    self.payload.as_ptr(),
                    self.payload.len()
                ),
                2
            );
            assert_eq!(
                (self.write)(
                    self.p.as_ptr(),
                    self.rom_crc,
                    self.rom_len,
                    self.payload.as_ptr(),
                    0
                ),
                3
            );
        }
    }
}

#[test]
fn state_file() {
    let work = tempfile::tempdir().unwrap();
    let lib = compile(work.path(), &["state_file.c", "save_file.c"]);
    // SAFETY: These signatures match the fixture exports. The library outlives all borrowed function pointers.
    unsafe {
        let crc = lib
            .get::<unsafe extern "C" fn(*const c_void, usize) -> u32>(b"state_file_crc32")
            .unwrap();
        let write = lib.get::<Write>(b"state_file_write").unwrap();
        let read = lib.get::<Read>(b"state_file_read").unwrap();
        let rom = b"example ROM identity";
        let rom_crc = crc(rom.as_ptr().cast(), rom.len());
        let payload: Vec<u8> = (0..4097).map(|i| ((i * 37 + 11) & 0xff) as u8).collect();
        let output = vec![0xa5; payload.len()];
        let path = work.path().join("game.gb.state");
        let cpath_value = cpath(&path);
        let rom_len = rom.len() as u32;
        let mut state = StateFile {
            path: &path,
            p: &cpath_value,
            read: *read,
            write: *write,
            rom_crc,
            rom_len,
            payload: &payload,
            output,
        };
        state.round_trip();
        let original = fs::read(&path).unwrap();
        state.reject_corruption(&original);
        state.recover_backup(work.path(), &original);
        assert_eq!(crc(b"123456789".as_ptr().cast(), 9), 0xcbf43926);
    }
}
