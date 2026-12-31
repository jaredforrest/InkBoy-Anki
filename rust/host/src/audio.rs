mod mandarin;
use anyhow::{Context, Result, ensure};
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

mod metadata;
use metadata::audio_pairs;

mod collection;
use collection::clips;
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
    fn write_clip(
        &self,
        root: &Path,
        filename: &str,
        text: &str,
        original: Option<PathBuf>,
    ) -> Result<()> {
        let directory = tempfile::tempdir_in(root)?;
        let source = if let Some(source) = original {
            source
        } else {
            let speech = directory.path().join("speech.wav");
            let mut process = Command::new("piper")
                .arg("--model")
                .arg(self.tts_model.as_ref().context("missing TTS model")?)
                .arg("--output_file")
                .arg(&speech)
                .stdin(Stdio::piped())
                .spawn()?;
            process
                .stdin
                .take()
                .context("missing Piper input")?
                .write_all(text.as_bytes())?;
            ensure!(process.wait()?.success(), "Piper synthesis failed");

            speech
        };
        let temporary = directory.path().join("clip.pcm");
        convert(&source, &temporary)?;
        fs::rename(temporary, root.join(filename))?;
        Ok(())
    }
    fn validate_inputs(&self) -> Result<()> {
        ensure!(self.collection.is_file(), "collection must exist");
        ensure!(self.media.is_dir(), "media directory must exist");
        ensure!(self.sd.is_dir(), "SD mount must exist");
        Ok(())
    }
    pub fn run(&self) -> Result<()> {
        self.validate_inputs()?;
        let root = self.sd.join("inkboy/audio");
        fs::create_dir_all(&root)?;
        let clips = clips(&self.collection)?;
        let mut tasks = Vec::new();
        let mut names = HashMap::new();
        let (mut converted, mut missing, mut synthesized) = (0, 0, 0);
        for (key, (name, text)) in &clips {
            let hash = clip_hash(key, name.is_none()).context("invalid audio cache key")?;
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
            let generated = original.is_none();
            self.write_clip(&root, filename, text, original)?;
            if generated {
                synthesized += 1;
            }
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

fn clip_hash(key: &str, synthesize: bool) -> Option<u64> {
    if let Some(value) = key.strip_prefix("tts:").filter(|_| synthesize) {
        media::cache_key(value.as_bytes(), u32::MAX, 0)
    } else {
        let field = format!("[sound:{key}]");
        media::cache_key(field.as_bytes(), 0, u32::MAX)
    }
}
#[cfg(test)]
mod tests;
