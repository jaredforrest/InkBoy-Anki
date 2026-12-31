use super::{
    BTreeMap, Clip, Connection, FieldPair, HashMap, OpenFlags, Path, Regex, Result,
    UnicodeCaseFold, audio_pairs,
};
type Names = HashMap<i64, HashMap<String, usize>>;
type Templates = HashMap<(i64, i64), Vec<FieldPair>>;
fn names(db: &Connection) -> Result<Names> {
    let mut field_names: HashMap<i64, HashMap<String, usize>> = HashMap::new();
    let mut stmt = db.prepare("select ntid,ord,name from fields")?;
    for row in stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, u32>(1)?,
            row.get::<_, String>(2)?,
        ))
    })? {
        let (model, ordinal, name) = row?;
        field_names
            .entry(model)
            .or_default()
            .insert(name, ordinal as usize);
    }
    Ok(field_names)
}
fn templates(db: &Connection, field_names: &Names) -> Result<Templates> {
    let mut templates = HashMap::new();
    let mut stmt = db.prepare("select ntid,ord,config from templates not indexed")?;
    let comment = regex::bytes::Regex::new(r"<!-- (inkboy:v[12]:[^\r\n]*?)\s*-->")?;
    let empty = HashMap::new();
    for row in stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, Vec<u8>>(2)?,
        ))
    })? {
        let (model, ordinal, config) = row?;
        if let Some(capture) = comment.captures(&config) {
            templates.insert(
                (model, ordinal),
                audio_pairs(
                    std::str::from_utf8(&capture[1])?,
                    field_names.get(&model).unwrap_or(&empty),
                )?,
            );
        }
    }
    Ok(templates)
}
fn add_entries(
    entries: &mut BTreeMap<String, Clip>,
    pairs: &[FieldPair],
    fields: &[&str],
    html: &Regex,
    sound: &Regex,
) {
    for &(recording, source) in pairs {
        let raw = source.and_then(|i| fields.get(i).copied()).unwrap_or("");
        let stripped = html.replace_all(raw, "");
        let text = html_escape::decode_html_entities(&stripped)
            .trim()
            .to_owned();
        if let Some(name) = recording
            .and_then(|i| fields.get(i))
            .and_then(|f| sound.captures(f))
            .map(|c| c[1].to_owned())
            .filter(|s| s.len() <= 255)
        {
            entries.insert(name.clone(), (Some(name), text));
        } else if !raw.is_empty() && !text.is_empty() {
            entries.insert(format!("tts:{raw}"), (None, text));
        }
    }
}
pub(super) fn clips(collection: &Path) -> Result<BTreeMap<String, Clip>> {
    let db = Connection::open_with_flags(collection, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.create_collation("unicase", |a, b| a.case_fold().cmp(b.case_fold()))?;
    let field_names = names(&db)?;
    let templates = templates(&db, &field_names)?;
    collect_entries(&db, &field_names, &templates)
}
fn collect_entries(
    db: &Connection,
    field_names: &Names,
    templates: &Templates,
) -> Result<BTreeMap<String, Clip>> {
    let empty = HashMap::new();
    let mut stmt =
        db.prepare("select distinct n.mid,c.ord,n.flds from notes n join cards c on c.nid=n.id")?;
    let sound = Regex::new(r"\[sound:([^\]\x1f]{1,255})\]")?;
    let html = Regex::new(r"<[^>]*>")?;
    let mut entries = BTreeMap::new();
    for row in stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
        ))
    })? {
        let (model, ordinal, raw_fields) = row?;
        let fields: Vec<_> = raw_fields.split('\x1f').collect();
        let fallback;
        let pairs = match templates
            .get(&(model, ordinal))
            .filter(|pairs| !pairs.is_empty())
        {
            Some(pairs) => pairs,
            None => {
                fallback = fields
                    .iter()
                    .find(|s| s.starts_with("inkboy:v1:") || s.starts_with("inkboy:v2:"))
                    .map(|s| audio_pairs(s, field_names.get(&model).unwrap_or(&empty)))
                    .transpose()?
                    .unwrap_or_default();
                &fallback
            }
        };
        add_entries(&mut entries, pairs, &fields, &html, &sound);
    }
    Ok(entries)
}
