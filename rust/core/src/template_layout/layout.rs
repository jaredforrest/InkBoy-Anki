use super::{
    SQLITE_OK, SQLITE_ROW, Statement, c_int, c_void, find, format, normal_model, ordinal,
    sqlite3_bind_int, trim,
};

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

fn skip_tag(format: &[u8]) -> Option<&[u8]> {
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
    Some(&format[end + 1..])
}
fn read_field(format: &[u8]) -> Option<(&[u8], &[u8])> {
    let field = format.strip_prefix(b"{{")?;
    let end = find(field, b"}}")?;
    Some((trim(&field[..end]), &field[end + 2..]))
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
            format = skip_tag(format)?;
            continue;
        }
        let (name, rest) = read_field(format)?;
        format = rest;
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

fn infer_layout(
    front: &[u8],
    back: &[u8],
    field: impl FnMut(&[u8]) -> Option<u8> + Copy,
    output: &mut [u8],
) -> Option<()> {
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

pub(super) unsafe fn resolve(
    db: *mut c_void,
    model: i64,
    template: u32,
    infer: bool,
    output: &mut [u8],
) -> Option<()> {
    // SAFETY: the caller keeps the connection open until all metadata has
    // been copied. The first bind parameter is the integer model id.
    let mut stmt = unsafe {
        Statement::prepare(
            db,
            c"select t.config,n.config from templates t join notetypes n on n.id=t.ntid \
            where t.ntid=? and t.ord=?",
            Some(model),
        )
    }
    .ok()?;
    // SAFETY: this query has a second parameter for the template ordinal.
    if unsafe { sqlite3_bind_int(stmt.0, 2, template as c_int) } != SQLITE_OK
        || stmt.step() != SQLITE_ROW
    {
        return None;
    }
    // SAFETY: column one holds the note type config. Finish decoding it before borrowing the template.
    let model_config = unsafe { stmt.blob(1) };
    if model_config.is_empty() || !normal_model(model_config) {
        return None;
    }
    // SAFETY: the same row starts with the template config. Keep the
    // statement stationary while the front and back reference its bytes.
    let blob = unsafe { stmt.blob(0) };
    let front = format(blob, 1)?;
    // SAFETY: ordinal uses a separate statement on the same live connection and does not retain name.
    let field = |name: &[u8]| unsafe { ordinal(db, model, name) };
    if explicit(front, &mut Output::new(output), field).is_some() {
        return Some(());
    }
    if !infer {
        return None;
    }
    let back = format(blob, 2)?;
    infer_layout(front, back, field, output)
}
