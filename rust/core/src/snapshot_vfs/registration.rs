#[cfg(target_arch = "xtensa")]
use super::allocator;
use super::{
    CANTOPEN, CStr, F_OK, File, METHODS, O_RDONLY, OK, READONLY, UnsafeCell, Vfs, access, c_char,
    c_int, mem, open, ptr, sqlite3_vfs_register,
};

unsafe extern "C" fn open_file(
    _: *mut Vfs,
    name: *const c_char,
    file: *mut File,
    flags: c_int,
    actual: *mut c_int,
) -> c_int {
    // SAFETY: SQLite reserves file_size bytes and requires null methods if opening fails.
    unsafe {
        ptr::write_bytes(file, 0, 1);
    }
    if name.is_null() || flags & 0x100 == 0 || flags & 1 == 0 {
        return CANTOPEN;
    }
    // SAFETY: SQLite retains the non-null database name and read-only open needs no extra argument.
    let fd = unsafe { open(name, O_RDONLY) };
    if fd < 0 {
        return CANTOPEN;
    }
    // SAFETY: The file slot fits File, METHODS is static and any requested flags slot is writable.
    unsafe {
        file.write(File {
            methods: &METHODS,
            fd,
        });
        if !actual.is_null() {
            actual.write(1);
        }
    }
    OK
}
unsafe extern "C" fn delete_file(_: *mut Vfs, _: *const c_char, _: c_int) -> c_int {
    READONLY
}
unsafe extern "C" fn access_file(
    _: *mut Vfs,
    name: *const c_char,
    flags: c_int,
    result: *mut c_int,
) -> c_int {
    // SAFETY: SQLite lends a terminated path and a writable output flag throughout xAccess.
    unsafe {
        result.write(c_int::from(flags != 1 && access(name, F_OK) == 0));
    }
    OK
}
unsafe extern "C" fn full_path(
    _: *mut Vfs,
    name: *const c_char,
    capacity: c_int,
    output: *mut c_char,
) -> c_int {
    if name.is_null() || capacity <= 0 {
        return CANTOPEN;
    }
    // SAFETY: The non-null SQLite filename is terminated and retained through path expansion.
    let bytes = unsafe { CStr::from_ptr(name) }.to_bytes_with_nul();
    if bytes.first() != Some(&b'/') || bytes.len() > capacity as usize {
        return CANTOPEN;
    }
    // SAFETY: SQLite supplies a separate output that fits the checked name including its terminator.
    unsafe {
        ptr::copy_nonoverlapping(name, output, bytes.len());
    }
    OK
}
unsafe extern "C" fn random_bytes(_: *mut Vfs, n: c_int, output: *mut c_char) -> c_int {
    if n > 0 {
        // SAFETY: SQLite passes a writable output covering the requested positive byte count.
        unsafe {
            ptr::write_bytes(output, 0, n as usize);
        }
    }
    n
}
unsafe extern "C" fn sleep_us(_: *mut Vfs, n: c_int) -> c_int {
    n
}
unsafe extern "C" fn current_time(_: *mut Vfs, now: *mut f64) -> c_int {
    // SAFETY: The current-time callback receives a writable double result from SQLite.
    unsafe {
        now.write(0.);
    }
    1
}
struct NativeVfs(UnsafeCell<Vfs>);
// SAFETY: SQLite owns the VFS registration list and may change its link field.
// All calls into the single-threaded SQLite runtime are restricted to the reviewer task.
unsafe impl Sync for NativeVfs {}
static VFS: NativeVfs = NativeVfs(UnsafeCell::new(Vfs {
    version: 1,
    file_size: mem::size_of::<File>() as c_int,
    pathname: 1024,
    next: ptr::null_mut(),
    name: c"inkboy_snapshot".as_ptr(),
    app_data: ptr::null_mut(),
    open: open_file,
    delete: delete_file,
    access: access_file,
    full_path,
    dynamic: [None; 4],
    randomness: random_bytes,
    sleep: sleep_us,
    current_time,
    extensions: [None; 5],
}));

#[unsafe(no_mangle)]
/// # Safety
/// Caller must own the single-threaded SQLite runtime for the duration.
pub unsafe extern "C" fn snapshot_vfs_register() -> c_int {
    #[cfg(target_arch = "xtensa")]
    {
        // SAFETY: The caller owns the embedded SQLite runtime while configuring its allocator.
        let status = unsafe { allocator::configure() };
        if status != 0 {
            return status;
        }
    }
    // SAFETY: The VFS storage and method table are static and registration is exclusive to the reviewer.
    unsafe { sqlite3_vfs_register(VFS.0.get(), 0) }
}
/// # Safety
/// Only SQLite's initialization routine may call this entry point.
pub unsafe extern "C" fn sqlite3_os_init() -> c_int {
    // SAFETY: SQLite serializes platform initialization and the default VFS outlives all open files.
    unsafe { sqlite3_vfs_register(VFS.0.get(), 1) }
}
pub extern "C" fn sqlite3_os_end() -> c_int {
    0
}
const _: unsafe extern "C" fn() -> c_int = snapshot_vfs_register;
