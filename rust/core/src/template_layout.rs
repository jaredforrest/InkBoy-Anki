//! Resolve template metadata from a collection or infer a simple layout.
use crate::{
    deck_config::{Statement, reader},
    protobuf::Field,
};
use core::{
    ffi::{c_char, c_int, c_void},
    ptr, slice,
};

const CAPACITY: usize = 1024;
const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;

unsafe extern "C" {
    fn sqlite3_bind_int(stmt: *mut c_void, index: c_int, value: c_int) -> c_int;
    fn sqlite3_bind_text(
        stmt: *mut c_void,
        index: c_int,
        value: *const c_char,
        length: c_int,
        destroy: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int;
    fn sqlite3_column_int(stmt: *mut c_void, column: c_int) -> c_int;
}

fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    bytes
        .windows(needle.len())
        .position(|candidate| candidate == needle)
}

fn trim(mut bytes: &[u8]) -> &[u8] {
    while bytes.first().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[1..];
    }
    while bytes.last().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

fn normal_model(bytes: &[u8]) -> bool {
    let mut reader = reader(bytes);
    let mut field = Field::default();
    loop {
        // SAFETY: the model blob remains borrowed while the reader advances within its bounds.
        match unsafe { reader.next(&mut field) } {
            0 => return true,
            1 if field.field == 1 && field.wire == 0 && field.integer != 0 => return false,
            1 => (),
            _ => return false,
        }
    }
}

fn format(bytes: &[u8], number: u32) -> Option<&[u8]> {
    let mut reader = reader(bytes);
    let mut field = Field::default();
    // SAFETY: field is independent local storage and bytes outlives the template reader.
    while unsafe { reader.next(&mut field) } > 0 {
        if field.field == number && field.wire == 2 {
            if field.length > 32768 {
                return None;
            }
            // SAFETY: the reader validated this wire-two range against bytes, which owns the result.
            let content = unsafe { slice::from_raw_parts(field.bytes, field.length) };
            return (!content.contains(&0)).then_some(content);
        }
    }
    None
}

unsafe fn ordinal(db: *mut c_void, model: i64, name: &[u8]) -> Option<u8> {
    // SAFETY: the borrowed connection stays open through lookup. Model binds the first parameter.
    let stmt = unsafe {
        Statement::prepare(
            db,
            c"select ord from fields where ntid=? and name COLLATE BINARY=?",
            Some(model),
        )
    }
    .ok()?;
    let length = c_int::try_from(name.len()).ok()?;
    // SAFETY: explicit length avoids scanning past the field name. The
    // borrowed bytes outlive this statement, which finalizes on return.
    if unsafe { sqlite3_bind_text(stmt.0, 2, name.as_ptr().cast(), length, None) } != SQLITE_OK
        || stmt.step() != SQLITE_ROW
    {
        return None;
    }
    // SAFETY: step yielded a row whose first and only column is ord.
    let index = unsafe { sqlite3_column_int(stmt.0, 0) };
    (0..32).contains(&index).then_some(index as u8)
}

/// # Safety
/// Database must be an open sqlite3 connection and output must have 1024 writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_template_layout(
    db: *mut c_void,
    model: i64,
    template: u32,
    infer: bool,
    output: *mut c_char,
) -> bool {
    if output.is_null() {
        return false;
    }
    // SAFETY: the caller provides an exclusive 1024-byte slot that may
    // be uninitialized. Initialize it before forming a mutable slice.
    let bytes = unsafe {
        ptr::write_bytes(output, 0, CAPACITY);
        slice::from_raw_parts_mut(output.cast::<u8>(), CAPACITY)
    };
    // SAFETY: resolve borrows the non-null connection and the independent output until return.
    if db.is_null() || unsafe { resolve(db, model, template, infer, bytes) }.is_none() {
        bytes[0] = 0;
        false
    } else {
        true
    }
}

mod layout;
use layout::resolve;
