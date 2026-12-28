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

mod file;
mod registration;
use file::METHODS;
pub use registration::{snapshot_vfs_register, sqlite3_os_end, sqlite3_os_init};
#[cfg(target_arch = "xtensa")]
mod allocator;
