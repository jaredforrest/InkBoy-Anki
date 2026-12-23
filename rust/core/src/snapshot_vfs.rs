//! SQLite's read-only VFS for an immutable collection snapshot.
use crate::target_abi::posix::{EINTR, F_OK, O_RDONLY, Offset, SEEK_CUR, SEEK_END, SEEK_SET};
use core::{
    cell::UnsafeCell,
    ffi::{CStr, c_char, c_int, c_void},
    mem, ptr,
};
const OK: c_int = 0;
const READONLY: c_int = 8;
const CANTOPEN: c_int = 14;
const IOERR: c_int = 10;
type Placeholder = Option<unsafe extern "C" fn()>;

#[repr(C)]
struct File {
    methods: *const Io,
    fd: c_int,
}
#[cfg(target_arch = "xtensa")]
const _: () = {
    use crate::target_abi::sdk;
    assert!(core::mem::offset_of!(File, methods) == sdk::SQLITE_FILE_pMethods);
    assert!(core::mem::offset_of!(File, fd) >= sdk::SQLITE_FILE_SIZE);
    assert!(core::mem::align_of::<File>() >= sdk::SQLITE_FILE_ALIGN);
};

#[repr(C)]
struct Io {
    version: c_int,
    close: unsafe extern "C" fn(*mut File) -> c_int,
    read: unsafe extern "C" fn(*mut File, *mut c_void, c_int, i64) -> c_int,
    write: unsafe extern "C" fn(*mut File, *const c_void, c_int, i64) -> c_int,
    truncate: unsafe extern "C" fn(*mut File, i64) -> c_int,
    sync: unsafe extern "C" fn(*mut File, c_int) -> c_int,
    size: unsafe extern "C" fn(*mut File, *mut i64) -> c_int,
    lock: unsafe extern "C" fn(*mut File, c_int) -> c_int,
    unlock: unsafe extern "C" fn(*mut File, c_int) -> c_int,
    reserved: unsafe extern "C" fn(*mut File, *mut c_int) -> c_int,
    control: unsafe extern "C" fn(*mut File, c_int, *mut c_void) -> c_int,
    sector: unsafe extern "C" fn(*mut File) -> c_int,
    characteristics: unsafe extern "C" fn(*mut File) -> c_int,
    extensions: [Placeholder; 6],
}
crate::target_abi::layout!(Io, SQLITE3_IO_METHODS_SIZE, SQLITE3_IO_METHODS_ALIGN,
    version => SQLITE3_IO_METHODS_iVersion,
    close => SQLITE3_IO_METHODS_xClose,
    read => SQLITE3_IO_METHODS_xRead,
    write => SQLITE3_IO_METHODS_xWrite,
    truncate => SQLITE3_IO_METHODS_xTruncate,
    sync => SQLITE3_IO_METHODS_xSync,
    size => SQLITE3_IO_METHODS_xFileSize,
    lock => SQLITE3_IO_METHODS_xLock,
    unlock => SQLITE3_IO_METHODS_xUnlock,
    reserved => SQLITE3_IO_METHODS_xCheckReservedLock,
    control => SQLITE3_IO_METHODS_xFileControl,
    sector => SQLITE3_IO_METHODS_xSectorSize,
    characteristics => SQLITE3_IO_METHODS_xDeviceCharacteristics,
    extensions => SQLITE3_IO_METHODS_xShmMap,
);
#[repr(C)]
struct Vfs {
    version: c_int,
    file_size: c_int,
    pathname: c_int,
    next: *mut Vfs,
    name: *const c_char,
    app_data: *mut c_void,
    open: unsafe extern "C" fn(*mut Vfs, *const c_char, *mut File, c_int, *mut c_int) -> c_int,
    delete: unsafe extern "C" fn(*mut Vfs, *const c_char, c_int) -> c_int,
    access: unsafe extern "C" fn(*mut Vfs, *const c_char, c_int, *mut c_int) -> c_int,
    full_path: unsafe extern "C" fn(*mut Vfs, *const c_char, c_int, *mut c_char) -> c_int,
    dynamic: [Placeholder; 4],
    randomness: unsafe extern "C" fn(*mut Vfs, c_int, *mut c_char) -> c_int,
    sleep: unsafe extern "C" fn(*mut Vfs, c_int) -> c_int,
    current_time: unsafe extern "C" fn(*mut Vfs, *mut f64) -> c_int,
    extensions: [Placeholder; 5],
}
crate::target_abi::layout!(Vfs, SQLITE3_VFS_SIZE, SQLITE3_VFS_ALIGN,
    version => SQLITE3_VFS_iVersion,
    file_size => SQLITE3_VFS_szOsFile,
    pathname => SQLITE3_VFS_mxPathname,
    next => SQLITE3_VFS_pNext,
    name => SQLITE3_VFS_zName,
    app_data => SQLITE3_VFS_pAppData,
    open => SQLITE3_VFS_xOpen,
    delete => SQLITE3_VFS_xDelete,
    access => SQLITE3_VFS_xAccess,
    full_path => SQLITE3_VFS_xFullPathname,
    dynamic => SQLITE3_VFS_xDlOpen,
    randomness => SQLITE3_VFS_xRandomness,
    sleep => SQLITE3_VFS_xSleep,
    current_time => SQLITE3_VFS_xCurrentTime,
    extensions => SQLITE3_VFS_xGetLastError,
);
unsafe extern "C" {
    fn open(name: *const c_char, flags: c_int, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn read(fd: c_int, buffer: *mut c_void, amount: usize) -> isize;
    fn lseek(fd: c_int, offset: Offset, whence: c_int) -> Offset;
    fn access(name: *const c_char, mode: c_int) -> c_int;
    fn sqlite3_vfs_register(vfs: *mut Vfs, default: c_int) -> c_int;
}
unsafe extern "C" fn close_file(file: *mut File) -> c_int {
    if unsafe { close((*file).fd) } == 0 {
        OK
    } else {
        IOERR | (16 << 8)
    }
}
unsafe extern "C" fn read_file(
    file: *mut File,
    buffer: *mut c_void,
    amount: c_int,
    offset: i64,
) -> c_int {
    let position = offset as Offset;
    if position as i64 != offset {
        return IOERR | (22 << 8);
    }
    let fd = unsafe { (*file).fd };
    if offset < 0 || amount < 0 || unsafe { lseek(fd, position, SEEK_SET) } != position {
        return IOERR | (22 << 8);
    }
    let mut remaining = amount as usize;
    let mut cursor = buffer.cast::<u8>();
    while remaining != 0 {
        let bytes = unsafe { read(fd, cursor.cast(), remaining) };
        if bytes < 0 && crate::journal::errno() == EINTR {
            continue;
        }
        if bytes < 0 {
            return IOERR | (1 << 8);
        }
        if bytes == 0 {
            unsafe {
                ptr::write_bytes(cursor, 0, remaining);
            }
            return IOERR | (2 << 8);
        }
        remaining -= bytes as usize;
        cursor = unsafe { cursor.add(bytes as usize) };
    }
    OK
}
unsafe extern "C" fn write_file(_: *mut File, _: *const c_void, _: c_int, _: i64) -> c_int {
    READONLY
}
unsafe extern "C" fn truncate_file(_: *mut File, _: i64) -> c_int {
    READONLY
}
unsafe extern "C" fn sync_file(_: *mut File, _: c_int) -> c_int {
    READONLY
}
unsafe extern "C" fn file_size(file: *mut File, size: *mut i64) -> c_int {
    // All reads seek explicitly, but restore the offset to retain the stat-like contract.
    let fd = unsafe { (*file).fd };
    let previous = unsafe { lseek(fd, 0, SEEK_CUR) };
    if previous < 0 {
        return IOERR | (7 << 8);
    }
    let end = unsafe { lseek(fd, 0, SEEK_END) };
    if unsafe { lseek(fd, previous, SEEK_SET) } != previous || end < 0 {
        return IOERR | (7 << 8);
    }
    unsafe {
        size.write(end as i64);
    }
    OK
}
unsafe extern "C" fn lock_file(_: *mut File, lock: c_int) -> c_int {
    if lock <= 1 { OK } else { READONLY }
}
unsafe extern "C" fn unlock_file(_: *mut File, _: c_int) -> c_int {
    OK
}
unsafe extern "C" fn reserved_lock(_: *mut File, result: *mut c_int) -> c_int {
    unsafe {
        result.write(0);
    }
    OK
}
unsafe extern "C" fn control_file(_: *mut File, _: c_int, _: *mut c_void) -> c_int {
    12
}
unsafe extern "C" fn sector(_: *mut File) -> c_int {
    512
}
unsafe extern "C" fn characteristics(_: *mut File) -> c_int {
    0x2000
}
static METHODS: Io = Io {
    version: 1,
    close: close_file,
    read: read_file,
    write: write_file,
    truncate: truncate_file,
    sync: sync_file,
    size: file_size,
    lock: lock_file,
    unlock: unlock_file,
    reserved: reserved_lock,
    control: control_file,
    sector,
    characteristics,
    extensions: [None; 6],
};
unsafe extern "C" fn open_file(
    _: *mut Vfs,
    name: *const c_char,
    file: *mut File,
    flags: c_int,
    actual: *mut c_int,
) -> c_int {
    unsafe {
        ptr::write_bytes(file, 0, 1);
    }
    if name.is_null() || flags & 0x100 == 0 || flags & 1 == 0 {
        return CANTOPEN;
    }
    let fd = unsafe { open(name, O_RDONLY) };
    if fd < 0 {
        return CANTOPEN;
    }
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
    let bytes = unsafe { CStr::from_ptr(name) }.to_bytes_with_nul();
    if bytes.first() != Some(&b'/') || bytes.len() > capacity as usize {
        return CANTOPEN;
    }
    unsafe {
        ptr::copy_nonoverlapping(name, output, bytes.len());
    }
    OK
}
unsafe extern "C" fn random_bytes(_: *mut Vfs, n: c_int, output: *mut c_char) -> c_int {
    if n > 0 {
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

#[cfg(target_arch = "xtensa")]
mod allocator {
    use super::*;
    const CAPS: u32 = (1 << 10) | (1 << 2);
    unsafe extern "C" {
        fn heap_caps_malloc(size: usize, caps: u32) -> *mut c_void;
        fn heap_caps_realloc(memory: *mut c_void, size: usize, caps: u32) -> *mut c_void;
        fn heap_caps_get_allocated_size(memory: *mut c_void) -> usize;
        fn free(memory: *mut c_void);
        fn sqlite3_config(operation: c_int, ...) -> c_int;
    }
    #[repr(C)]
    struct Methods {
        alloc: unsafe extern "C" fn(c_int) -> *mut c_void,
        free: unsafe extern "C" fn(*mut c_void),
        realloc: unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_void,
        size: unsafe extern "C" fn(*mut c_void) -> c_int,
        round: unsafe extern "C" fn(c_int) -> c_int,
        init: unsafe extern "C" fn(*mut c_void) -> c_int,
        shutdown: unsafe extern "C" fn(*mut c_void),
        data: *mut c_void,
    }
    crate::target_abi::layout!(Methods, SQLITE3_MEM_METHODS_SIZE, SQLITE3_MEM_METHODS_ALIGN,
        alloc => SQLITE3_MEM_METHODS_xMalloc,
        free => SQLITE3_MEM_METHODS_xFree,
        realloc => SQLITE3_MEM_METHODS_xRealloc,
        size => SQLITE3_MEM_METHODS_xSize,
        round => SQLITE3_MEM_METHODS_xRoundup,
        init => SQLITE3_MEM_METHODS_xInit,
        shutdown => SQLITE3_MEM_METHODS_xShutdown,
        data => SQLITE3_MEM_METHODS_pAppData,
    );
    unsafe extern "C" fn alloc(size: c_int) -> *mut c_void {
        if size > 0 {
            unsafe { heap_caps_malloc(size as usize, CAPS) }
        } else {
            ptr::null_mut()
        }
    }
    unsafe extern "C" fn release(memory: *mut c_void) {
        unsafe {
            free(memory);
        }
    }
    unsafe extern "C" fn realloc(memory: *mut c_void, size: c_int) -> *mut c_void {
        if size > 0 {
            unsafe { heap_caps_realloc(memory, size as usize, CAPS) }
        } else {
            ptr::null_mut()
        }
    }
    unsafe extern "C" fn size(memory: *mut c_void) -> c_int {
        if memory.is_null() {
            0
        } else {
            (unsafe { heap_caps_get_allocated_size(memory) }) as c_int
        }
    }
    unsafe extern "C" fn round(size: c_int) -> c_int {
        if size > 0 && size < c_int::MAX - 7 {
            (size + 7) & !7
        } else {
            0
        }
    }
    unsafe extern "C" fn init(_: *mut c_void) -> c_int {
        0
    }
    unsafe extern "C" fn shutdown(_: *mut c_void) {}
    use core::sync::atomic::{AtomicBool, Ordering};
    static CONFIGURED: AtomicBool = AtomicBool::new(false);
    pub unsafe fn configure() -> c_int {
        // The firmware initializes SQLite on its single review task.
        if CONFIGURED.load(Ordering::Acquire) {
            return 0;
        }
        let mut methods = Methods {
            alloc,
            free: release,
            realloc,
            size,
            round,
            init,
            shutdown,
            data: ptr::null_mut(),
        };
        let status = unsafe { sqlite3_config(4, &mut methods as *mut Methods) };
        if status == 0 {
            CONFIGURED.store(true, Ordering::Release);
        }
        status
    }
}
#[unsafe(no_mangle)]
/// # Safety
/// Caller must own the single-threaded SQLite runtime for the duration.
pub unsafe extern "C" fn snapshot_vfs_register() -> c_int {
    #[cfg(target_arch = "xtensa")]
    {
        let status = unsafe { allocator::configure() };
        if status != 0 {
            return status;
        }
    }
    unsafe { sqlite3_vfs_register(VFS.0.get(), 0) }
}
#[unsafe(no_mangle)]
/// # Safety
/// Only SQLite's initialization routine may call this entry point.
pub unsafe extern "C" fn sqlite3_os_init() -> c_int {
    unsafe { sqlite3_vfs_register(VFS.0.get(), 1) }
}
#[unsafe(no_mangle)]
pub extern "C" fn sqlite3_os_end() -> c_int {
    0
}
