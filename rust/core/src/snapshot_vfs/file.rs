use super::{
    EINTR, File, IOERR, Io, OK, Offset, READONLY, SEEK_CUR, SEEK_END, SEEK_SET, c_int, c_void,
    close, lseek, ptr, read,
};

unsafe extern "C" fn close_file(file: *mut File) -> c_int {
    // SAFETY: SQLite calls xClose once on a File initialized by a successful open.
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
    // SAFETY: SQLite retains the opened file throughout this read callback.
    let fd = unsafe { (*file).fd };
    // SAFETY: The position fits the platform offset type and the open snapshot descriptor is seekable.
    if offset < 0 || amount < 0 || unsafe { lseek(fd, position, SEEK_SET) } != position {
        return IOERR | (22 << 8);
    }
    let mut remaining = amount as usize;
    let mut cursor = buffer.cast::<u8>();
    while remaining != 0 {
        // SAFETY: The SQLite output still has remaining writable bytes at the current cursor.
        let bytes = unsafe { read(fd, cursor.cast(), remaining) };
        if bytes < 0 && crate::journal::errno() == EINTR {
            continue;
        }
        if bytes < 0 {
            return IOERR | (1 << 8);
        }
        if bytes == 0 {
            // SAFETY: The unread suffix belongs to SQLite's output buffer and must be zeroed on short reads.
            unsafe {
                ptr::write_bytes(cursor, 0, remaining);
            }
            return IOERR | (2 << 8);
        }
        remaining -= bytes as usize;
        // SAFETY: A positive read advances by at most remaining, possibly reaching one past the buffer.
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
    // SAFETY: SQLite calls xFileSize on an initialized snapshot with a live descriptor.
    let fd = unsafe { (*file).fd };
    // SAFETY: SEEK_CUR with zero displacement reads the open descriptor's current position.
    let previous = unsafe { lseek(fd, 0, SEEK_CUR) };
    if previous < 0 {
        return IOERR | (7 << 8);
    }
    // SAFETY: The snapshot remains open and no other reader shares its position during this callback.
    let end = unsafe { lseek(fd, 0, SEEK_END) };
    // SAFETY: The previous successful position query supplies an offset on the same descriptor.
    if unsafe { lseek(fd, previous, SEEK_SET) } != previous || end < 0 {
        return IOERR | (7 << 8);
    }
    // SAFETY: SQLite lends one writable 64-bit result slot to xFileSize.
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
    // SAFETY: SQLite provides writable integer storage for the reserved lock query.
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
pub(super) static METHODS: Io = Io {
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
