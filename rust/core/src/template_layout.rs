//! Resolve template metadata from a collection or infer a simple layout.
use crate::protobuf::{Field, Reader};
use core::{
    ffi::{c_char, c_int, c_void},
    ptr, slice,
};

const CAPACITY: usize = 1024;
const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;

unsafe extern "C" {
    fn sqlite3_prepare_v2(
        db: *mut c_void,
        sql: *const c_char,
        size: c_int,
        stmt: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_bind_int64(stmt: *mut c_void, index: c_int, value: i64) -> c_int;
    fn sqlite3_bind_int(stmt: *mut c_void, index: c_int, value: c_int) -> c_int;
    fn sqlite3_bind_text(
        stmt: *mut c_void,
        index: c_int,
        value: *const c_char,
        length: c_int,
        destroy: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int;
    fn sqlite3_step(stmt: *mut c_void) -> c_int;
    fn sqlite3_column_int(stmt: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_blob(stmt: *mut c_void, column: c_int) -> *const c_void;
    fn sqlite3_column_bytes(stmt: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_finalize(stmt: *mut c_void) -> c_int;
}

struct Statement(*mut c_void);

impl Statement {
    unsafe fn prepare(db: *mut c_void, sql: &core::ffi::CStr) -> Option<Self> {
        let mut raw = ptr::null_mut();
        let status = unsafe { sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut raw, ptr::null_mut()) };
        let statement = Self(raw);
        (status == SQLITE_OK).then_some(statement)
    }
    fn step(&self) -> c_int {
        unsafe { sqlite3_step(self.0) }
    }
    fn blob(&self, column: c_int) -> Option<&[u8]> {
        let raw = unsafe { sqlite3_column_blob(self.0, column) };
        let length = unsafe { sqlite3_column_bytes(self.0, column) };
        if raw.is_null() || length <= 0 {
            return None;
        }
        Some(unsafe { slice::from_raw_parts(raw.cast::<u8>(), length as usize) })
    }
}
impl Drop for Statement {
    fn drop(&mut self) {
        unsafe { sqlite3_finalize(self.0) };
    }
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

fn reader(bytes: &[u8]) -> Reader {
    Reader {
        cursor: bytes.as_ptr(),
        end: unsafe { bytes.as_ptr().add(bytes.len()) },
    }
}

fn empty_field() -> Field {
    Field {
        field: 0,
        wire: 0,
        integer: 0,
        bytes: ptr::null(),
        length: 0,
    }
}

fn normal_model(bytes: &[u8]) -> bool {
    let mut reader = reader(bytes);
    let mut field = empty_field();
    loop {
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
    let mut field = empty_field();
    while unsafe { reader.next(&mut field) } > 0 {
        if field.field == number && field.wire == 2 {
            if field.length > 32768 {
                return None;
            }
            let content = unsafe { slice::from_raw_parts(field.bytes, field.length) };
            return (!content.contains(&0)).then_some(content);
        }
    }
    None
}

unsafe fn ordinal(db: *mut c_void, model: i64, name: &[u8]) -> Option<u8> {
    let stmt = unsafe {
        Statement::prepare(
            db,
            c"select ord from fields where ntid=? and name COLLATE BINARY=?",
        )
    }?;
    if unsafe { sqlite3_bind_int64(stmt.0, 1, model) } != SQLITE_OK
        || unsafe { sqlite3_bind_text(stmt.0, 2, name.as_ptr().cast(), name.len() as c_int, None) }
            != SQLITE_OK
        || stmt.step() != SQLITE_ROW
    {
        return None;
    }
    let index = unsafe { sqlite3_column_int(stmt.0, 0) };
    (0..32).contains(&index).then_some(index as u8)
}

struct Output<'a> {
    bytes: &'a mut [u8],
    used: usize,
}

impl<'a> Output<'a> {
    fn new(bytes: &'a mut [u8]) -> Self {
        Self { bytes, used: 0 }
    }
    fn push(&mut self, data: &[u8]) -> Option<()> {
        let end = self.used.checked_add(data.len())?;
        if end >= self.bytes.len() {
            return None;
        }
        self.bytes[self.used..end].copy_from_slice(data);
        self.used = end;
        self.bytes[end] = 0;
        Some(())
    }
    fn ordinal(&mut self, index: u8) -> Option<()> {
        if index >= 10 {
            self.push(&[b'0' + index / 10])?;
        }
        self.push(&[b'0' + index % 10])
    }
}

fn explicit(
    front: &[u8],
    output: &mut Output<'_>,
    mut ordinal: impl FnMut(&[u8]) -> Option<u8>,
) -> Option<()> {
    let start = find(front, b"<!-- inkboy:v2:").or_else(|| find(front, b"<!-- inkboy:v1:"))? + 5;
    let end = start + find(&front[start..], b"-->")?;
    let mut content = &front[start..end];
    while content.last().is_some_and(u8::is_ascii_whitespace) {
        content = &content[..content.len() - 1];
    }
    while !content.is_empty() {
        if content.starts_with(b"@{") {
            let end = 2 + content[2..].iter().position(|&b| b == b'}')?;
            if end == 2 {
                return None;
            }
            output.ordinal(ordinal(&content[2..end])?)?;
            content = &content[end + 1..];
        } else {
            output.push(&content[..1])?;
            content = &content[1..];
        }
    }
    (output.used != 0).then_some(())
}

fn infer_side(
    mut format: &[u8],
    answer: bool,
    output: &mut Output<'_>,
    mut ordinal: impl FnMut(&[u8]) -> Option<u8>,
) -> Option<()> {
    while !format.is_empty() {
        if format[0].is_ascii_whitespace() {
            format = &format[1..];
            continue;
        }
        if format.starts_with(b"<!--") {
            let end = 4 + find(&format[4..], b"-->")? + 3;
            format = &format[end..];
            continue;
        }
        if format[0] == b'<' {
            let end = format.iter().position(|&b| b == b'>')?;
            let tag = format[1..end].strip_prefix(b"/").unwrap_or(&format[1..end]);
            let length = tag.iter().take_while(|b| b.is_ascii_alphabetic()).count();
            let name = &tag[..length];
            if !matches!(name, b"div" | b"span" | b"p" | b"br" | b"hr") {
                return None;
            }
            let mut attributes = &tag[length..];
            while attributes.first().is_some_and(u8::is_ascii_whitespace) {
                attributes = &attributes[1..];
            }
            if attributes == b"/" {
                attributes = b"";
            }
            if !attributes.is_empty()
                && !(name == b"hr" && matches!(attributes, b"id=\"answer\"" | b"id=answer"))
            {
                return None;
            }
            format = &format[end + 1..];
            continue;
        }
        let field = format.strip_prefix(b"{{")?;
        let end = find(field, b"}}")?;
        let name = trim(&field[..end]);
        format = &field[end + 2..];
        if answer && name == b"FrontSide" {
            continue;
        }
        if name.is_empty() || name.contains(&b':') {
            return None;
        }
        if output.used != 0 {
            output.push(b",")?;
        }
        output.ordinal(ordinal(name)?)?;
    }
    (output.used != 0).then_some(())
}

unsafe fn resolve(
    db: *mut c_void,
    model: i64,
    template: u32,
    infer: bool,
    output: &mut [u8],
) -> Option<()> {
    let stmt = unsafe {
        Statement::prepare(db, c"select t.config,n.config from templates t join notetypes n on n.id=t.ntid where t.ntid=? and t.ord=?")
    }?;
    if unsafe { sqlite3_bind_int64(stmt.0, 1, model) } != SQLITE_OK
        || unsafe { sqlite3_bind_int(stmt.0, 2, template as c_int) } != SQLITE_OK
        || stmt.step() != SQLITE_ROW
        || !normal_model(stmt.blob(1)?)
    {
        return None;
    }
    let blob = stmt.blob(0)?;
    let front = format(blob, 1)?;
    let field = |name: &[u8]| unsafe { ordinal(db, model, name) };
    if explicit(front, &mut Output::new(output), field).is_some() {
        return Some(());
    }
    if !infer {
        return None;
    }
    let back = format(blob, 2)?;
    let mut q = [0; 96];
    let mut a = [0; 96];
    let mut qout = Output::new(&mut q);
    let mut aout = Output::new(&mut a);
    infer_side(front, false, &mut qout, field)?;
    infer_side(back, true, &mut aout, field)?;
    let mut result = Output::new(output);
    result.push(b"inkboy:v1:front=")?;
    result.push(&qout.bytes[..qout.used])?;
    result.push(b";back=")?;
    result.push(&aout.bytes[..aout.used])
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
    let bytes = unsafe { slice::from_raw_parts_mut(output.cast::<u8>(), CAPACITY) };
    bytes[0] = 0;
    if db.is_null() || unsafe { resolve(db, model, template, infer, bytes) }.is_none() {
        bytes[0] = 0;
        false
    } else {
        true
    }
}
