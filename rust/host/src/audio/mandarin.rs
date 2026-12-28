//! Optional persistent Kokoro workers for Mandarin speech-source fields.
use anyhow::{Context, Result, ensure};
use clap::Args;
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

#[derive(Args)]
pub(super) struct Mandarin {
    /// Extracted kokoro-multi-lang-v1_1 directory. Replaces Piper for Chinese text.
    #[arg(long, conflicts_with = "tts_model")]
    pub kokoro: Option<PathBuf>,
    /// Path to the optional sherpa-onnx worker.
    #[arg(long, requires = "kokoro")]
    kokoro_worker: Option<PathBuf>,
    /// Chinese speaker, 3 through 102.
    #[arg(long, default_value_t=8,value_parser=clap::value_parser!(u8).range(3..=102))]
    kokoro_voice: u8,
    /// Concurrent workers. Each loads a full model.
    #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u8).range(1..=8))]
    kokoro_jobs: u8,
    /// Local JSON mapping exact spoken text to alternate readings.
    #[arg(long, requires = "kokoro")]
    readings: Option<PathBuf>,
    /// Reuse previously generated PCM files in this destination.
    #[arg(long, requires = "kokoro")]
    resume: bool,
}
pub(super) fn chinese(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c,'\u{3400}'..='\u{9fff}'|'\u{20000}'..='\u{323af}'))
}
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Reading {
    Text(String),
    Tokens(Vec<String>),
}

fn spoken(
    text: &str,
    readings: &HashMap<String, Reading>,
    vocabulary: &HashSet<&str>,
) -> Result<String> {
    let value = match readings.get(text) {
        None => text,
        Some(Reading::Text(value)) => value,
        Some(Reading::Tokens(tokens)) => {
            // Only explicit local overrides can send a pre-tokenized line.
            ensure!(
                (1..=128).contains(&tokens.len())
                    && tokens.iter().all(|t| {
                        vocabulary.contains(t.as_str())
                            && !t.contains(char::is_whitespace)
                            && !t.contains('\0')
                    }),
                "invalid Kokoro reading tokens"
            );
            let line = format!("\t{}", tokens.join(" "));
            ensure!(line.len() < 4095, "reading exceeds worker buffer");
            return Ok(line);
        }
    };
    let mut clean = value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('〇', "零");
    ensure!(
        !clean.is_empty() && !clean.chars().any(char::is_control) && clean.chars().count() <= 200,
        "invalid or overly long Mandarin field"
    );
    if !clean.ends_with(['。', '！', '？', '.', '?', '!']) {
        clean.push('。');
    }
    Ok(clean)
}
mod worker;
impl Mandarin {
    fn model_and_worker(&self) -> Result<(PathBuf, PathBuf)> {
        let model = self
            .kokoro
            .as_ref()
            .context("missing model")?
            .canonicalize()?;
        for f in [
            "model.onnx",
            "tokens.txt",
            "voices.bin",
            "lexicon-zh.txt",
            "lexicon-us-en.txt",
            "number-zh.fst",
            "date-zh.fst",
            "phone-zh.fst",
        ] {
            ensure!(model.join(f).is_file(), "missing Kokoro file {f}");
        }
        let worker = match &self.kokoro_worker {
            Some(p) => p.canonicalize()?,
            None => PathBuf::from("inkboy-kokoro"),
        };
        Ok((model, worker))
    }
    fn pending(
        &self,
        root: &Path,
        model: &Path,
        tasks: &[(String, &str)],
    ) -> Result<Vec<(PathBuf, String)>> {
        let readings: HashMap<String, Reading> = match &self.readings {
            Some(p) => serde_json::from_slice(&fs::read(p)?)?,
            None => HashMap::new(),
        };
        let token_file = fs::read_to_string(model.join("tokens.txt"))?;
        let vocabulary: HashSet<_> = token_file
            .lines()
            .filter_map(|l| l.rsplit_once(' ').map(|(key, _)| key))
            .collect();
        let mut pending = Vec::new();
        for (name, text) in tasks {
            let path = root.join(name);
            if self.resume
                && fs::metadata(&path).is_ok_and(|m| {
                    m.is_file() && m.len() > 0 && m.len() % 2 == 0 && m.len() <= 31250 * 120
                })
            {
                continue;
            }
            pending.push((path, spoken(text, &readings, &vocabulary)?));
        }
        Ok(pending)
    }
    pub fn prepare(&self, root: &Path, tasks: &[(String, &str)]) -> Result<usize> {
        if tasks.is_empty() {
            return Ok(0);
        }
        let (model, worker) = self.model_and_worker()?;
        let pending = self.pending(root, &model, tasks)?;
        let jobs = usize::from(self.kokoro_jobs).min(pending.len());
        eprintln!(
            "Mandarin: {} requested, {} to generate, {jobs} workers",
            tasks.len(),
            pending.len()
        );
        self.generate(root, &model, &worker, &pending, jobs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_are_exact_and_normalized_for_one_request() {
        let map = HashMap::from([("长".to_owned(), Reading::Text("常".to_owned()))]);
        let vocab = HashSet::new();
        assert_eq!(spoken("长", &map, &vocab).unwrap(), "常。");
        assert_eq!(spoken("长大", &map, &vocab).unwrap(), "长大。");
        assert_eq!(
            spoken("\t二〇二六\n年？", &map, &vocab).unwrap(),
            "二零二六 年？"
        );
        assert!(spoken("你\0好", &map, &vocab).is_err());
        assert!(spoken(&"好".repeat(201), &map, &vocab).is_err());
        assert!(!chinese("Hello"));
        assert!(chinese("你好"));
    }

    #[test]
    fn only_validated_tokens_can_bypass_the_lexicon() {
        let map: HashMap<String, Reading> =
            serde_json::from_str(r#"{"长":["ㄔ","ㄤ","2","."]}"#).unwrap();
        let vocab = HashSet::from(["ㄔ", "ㄤ", "2", "."]);
        assert_eq!(spoken("长", &map, &vocab).unwrap(), "\tㄔ ㄤ 2 .");
        assert!(spoken("长", &map, &HashSet::new()).is_err());
        assert_eq!(spoken("\t长", &map, &vocab).unwrap(), "长。");
    }
}
