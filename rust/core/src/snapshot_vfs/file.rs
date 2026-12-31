use super::{
    EINTR, File, IOERR, Io, OK, Offset, READONLY, SEEK_CUR, SEEK_END, SEEK_SET, c_int, c_void,
    close, lseek, ptr, read,
};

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
