mod mandarin;
use anyhow::{Result, ensure};
use clap::Args;
use inkboy_core::media;
use regex::Regex;
use rusqlite::{Connection, OpenFlags};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use unicode_casefold::UnicodeCaseFold;

#[derive(Args)]
pub struct PrepareAudio {
    collection: PathBuf,
    media: PathBuf,
    sd: PathBuf,
    #[arg(long)]
    tts_model: Option<PathBuf>,
    #[command(flatten)]
    mandarin: mandarin::Mandarin,
}

type FieldPair = (Option<usize>, Option<usize>);
type Clip = (Option<String>, String);

fn audio_pairs(metadata: &str, names: &HashMap<String, usize>) -> Vec<FieldPair> {
    if metadata == "inkboy:v1:language" {
        return vec![(Some(4), Some(0)), (Some(6), Some(5))];
    }
    if !metadata.starts_with("inkboy:v2:") {
        return Vec::new();
    }
    let fields = Regex::new(r"@\{([^}]+)\}").unwrap();
    let mut unresolved = false;
    let resolved = fields.replace_all(metadata, |capture: &regex::Captures<'_>| {
        match names.get(&capture[1]) {
            Some(ordinal) => ordinal.to_string(),
            None => {
                unresolved = true;
                String::new()
            }
        }
    });
    if unresolved {
        return Vec::new();
    }
    let components = Regex::new(r"(detail|context|voice)\(([^)]*)\)").unwrap();
    components
        .captures_iter(&resolved)
        .filter_map(|capture| {
            let args: Vec<_> = capture[2].split(',').collect();
            let (recording, source) = match &capture[1] {
                "detail" => (4, 5),
                "context" => (3, 4),
                _ => (1, 2),
            };
            let ordinal = |i| match *args.get(i)? {
                "-" => Some(None),
                text => Some(Some(text.parse().ok()?)),
            };
            Some((ordinal(recording)?, ordinal(source)?))
        })
        .collect()
}

fn clips(collection: &Path) -> Result<BTreeMap<String, Clip>> {
    let db = Connection::open_with_flags(collection, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.create_collation("unicase", |a, b| a.case_fold().cmp(b.case_fold()))?;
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
                ),
            );
        }
    }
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
                    .unwrap_or_default();
                &fallback
            }
        };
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
    Ok(entries)
}

fn valid_source(directory: &Path, name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains(['/', '\\']) || matches!(name, "." | "..") {
        return None;
    }
    let path = directory.join(name);
    if path.is_file() && path.canonicalize().ok()?.parent()? == directory.canonicalize().ok()? {
        Some(path)
    } else {
        None
    }
}

fn convert(source: &Path, temporary: &Path) -> Result<()> {
    crate::run(
        Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-y", "-i"])
            .arg(source)
            .args(["-vn", "-ac", "1", "-ar", "31250", "-t", "60", "-f", "s16le"])
            .arg(temporary),
    )?;
    let size = fs::metadata(temporary)?.len();
    ensure!(
        size > 0 && size % 2 == 0 && size <= 31250 * 60 * 2,
        "invalid converted audio"
    );
    fs::File::open(temporary)?.sync_all()?;
    Ok(())
}

impl PrepareAudio {
    pub fn run(&self) -> Result<()> {
        ensure!(
            self.collection.is_file() && self.media.is_dir() && self.sd.is_dir(),
            "collection, media and SD mount must exist"
        );
        let root = self.sd.join("inkboy/audio");
        fs::create_dir_all(&root)?;
        let clips = clips(&self.collection)?;
        let mut tasks = Vec::new();
        let mut names = HashMap::new();
        let (mut converted, mut missing, mut synthesized) = (0, 0, 0);
        for (key, (name, text)) in &clips {
            let hash = if let Some(value) = key.strip_prefix("tts:").filter(|_| name.is_none()) {
                media::cache_key(value.as_bytes(), u32::MAX, 0).unwrap()
            } else {
                let field = format!("[sound:{key}]");
                media::cache_key(field.as_bytes(), 0, u32::MAX).unwrap()
            };
            let filename = media::filename(hash);
            let filename = std::str::from_utf8(&filename[..20])?;
            ensure!(
                names.insert(hash, key).is_none(),
                "audio cache key collision"
            );
            let original = name
                .as_ref()
                .and_then(|name| valid_source(&self.media, name));
            if original.is_none() && self.mandarin.kokoro.is_some() && mandarin::chinese(text) {
                tasks.push((filename.to_owned(), text.as_str()));
                continue;
            }
            if original.is_none() && (self.tts_model.is_none() || text.is_empty()) {
                missing += 1;
                continue;
            }
            let directory = tempfile::tempdir_in(&root)?;
            let source = if let Some(source) = original {
                source
            } else {
                let speech = directory.path().join("speech.wav");
                let mut process = Command::new("piper")
                    .arg("--model")
                    .arg(self.tts_model.as_ref().unwrap())
                    .arg("--output_file")
                    .arg(&speech)
                    .stdin(Stdio::piped())
                    .spawn()?;
                process.stdin.take().unwrap().write_all(text.as_bytes())?;
                ensure!(process.wait()?.success(), "Piper synthesis failed");
                synthesized += 1;
                speech
            };
            let temporary = directory.path().join("clip.pcm");
            convert(&source, &temporary)?;
            fs::rename(temporary, root.join(filename))?;
            converted += 1;
        }
        let generated = self.mandarin.prepare(&root, &tasks)?;
        converted += generated;
        synthesized += generated;
        println!(
            "Prepared {converted} clips ({synthesized} synthesized); {missing} unavailable; {} referenced",
            clips.len()
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_audio_components_resolve_independent_of_deck() {
        let names = HashMap::from([
            ("Prompt".into(), 0),
            ("Answer".into(), 1),
            ("Clip".into(), 3),
        ]);
        assert_eq!(
            audio_pairs(
                "inkboy:v2:front=text(@{Prompt});back=voice(@{Answer},@{Clip},@{Answer})",
                &names
            ),
            vec![(Some(3), Some(1))]
        );
        assert!(
            audio_pairs("inkboy:v2:front=text(@{Missing});back=voice(1,3,1)", &names).is_empty()
        );
        assert_eq!(
            audio_pairs("inkboy:v1:language", &names),
            vec![(Some(4), Some(0)), (Some(6), Some(5))]
        );
    }
}
