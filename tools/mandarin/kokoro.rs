//! Synchronous, line-oriented host worker for the pinned Linux x86-64 SDK.
mod sdk;
use sdk::{
    SherpaOnnxCreateOfflineTts,
    SherpaOnnxDestroyOfflineTts,
    SherpaOnnxDestroyOfflineTtsGeneratedAudio,
    SherpaOnnxGenerationConfig,
    SherpaOnnxOfflineTts,
    SherpaOnnxOfflineTtsConfig,
    SherpaOnnxOfflineTtsGenerateWithConfig,
    SherpaOnnxWriteWave,
};
use std::{
    ffi::{CStr, CString},
    io::{self, BufRead, Read, Write},
    os::unix::ffi::OsStrExt,
    ptr,
};

struct Engine(*const SherpaOnnxOfflineTts);
impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: this unique handle was returned by CreateOfflineTts.
        unsafe {
            SherpaOnnxDestroyOfflineTts(self.0);
        }
    }
}
fn engine() -> Result<Engine, u8> {
    // SAFETY: the SDK's zero-initialized options are numeric fields and nullable pointers.
    let mut config: SherpaOnnxOfflineTtsConfig = unsafe { std::mem::zeroed() };
    let kokoro = &mut config.model.kokoro;
    kokoro.model = c"model.onnx".as_ptr();
    kokoro.voices = c"voices.bin".as_ptr();
    kokoro.tokens = c"tokens.txt".as_ptr();
    kokoro.lexicon = c"lexicon-zh.txt,lexicon-us-en.txt".as_ptr();
    kokoro.length_scale = 1.;
    config.model.num_threads = 1;
    config.model.provider = c"cpu".as_ptr();
    config.max_num_sentences = 1;
    config.silence_scale = 0.3;
    config.rule_fsts = c"date-zh.fst,number-zh.fst,phone-zh.fst".as_ptr();
    // SAFETY: all configured strings have static storage.
    let handle = unsafe { SherpaOnnxCreateOfflineTts(&config) };
    if handle.is_null() {
        Err(3)
    } else {
        Ok(Engine(handle))
    }
}
fn override_tokens(line: &[u8]) -> Result<Vec<CString>, u8> {
    let Some(words) = line.strip_prefix(b"\t") else {
        return Ok(Vec::new());
    };
    let tokens = words
        .split(|&byte| byte == b' ')
        .filter(|word| !word.is_empty())
        .take(129)
        .map(|word| CString::new(word).map_err(|_| 4))
        .collect::<Result<Vec<_>, _>>()?;
    if (1..=128).contains(&tokens.len()) {
        Ok(tokens)
    } else {
        Err(4)
    }
}
impl Engine {
    fn synthesize(&self, line: &[u8], voice: i32, output: &CStr) -> Result<(), u8> {
        let text = CString::new(line).map_err(|_| 4)?;
        let words = override_tokens(line)?;
        let pointers: Vec<_> = words.iter().map(|s| s.as_ptr()).collect();
        let count = pointers.len() as i32;
        // SAFETY: numeric fields and nullable pointers, matching the SDK's default initialization.
        let mut config: SherpaOnnxGenerationConfig = unsafe { std::mem::zeroed() };
        config.sid = voice;
        config.speed = 1.;
        config.silence_scale = 0.3;
        if count > 0 {
            config.tokens = pointers.as_ptr();
            config.tokens_lens = &count;
            config.tokens_num_sentences = 1;
        }
        // SAFETY: all borrowed token buffers, strings and lengths outlive this synchronous call.
        // The SDK owns the samples until the generated audio is destroyed below.
        unsafe {
            let audio = SherpaOnnxOfflineTtsGenerateWithConfig(
                self.0,
                text.as_ptr(),
                &config,
                None,
                ptr::null_mut(),
            );
            let a = audio.as_ref().ok_or(5)?;
            let ok = (1..=60 * 24000).contains(&a.n)
                && a.sample_rate == 24000
                && !a.samples.is_null()
                && SherpaOnnxWriteWave(a.samples, a.n, a.sample_rate, output.as_ptr()) != 0;
            SherpaOnnxDestroyOfflineTtsGeneratedAudio(audio);
            if ok { Ok(()) } else { Err(5) }
        }
    }
}
fn run() -> Result<(), u8> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [speaker, file] = args.as_slice() else {
        return Err(2);
    };
    let voice = speaker
        .to_str()
        .and_then(|s| s.trim_start().parse::<i32>().ok())
        .filter(|n| (3..=102).contains(n))
        .ok_or(2)?;
    let output = CString::new(file.as_bytes()).map_err(|_| 2)?;
    let worker = engine()?;
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        if input
            .by_ref()
            .take(4095)
            .read_until(b'\n', &mut line)
            .map_err(|_| 4)?
            == 0
        {
            return Ok(());
        }
        if line.pop() != Some(b'\n') || line.is_empty() {
            return Err(4);
        }
        worker.synthesize(&line, voice, &output)?;
        out.write_all(b"ok\n")
            .and_then(|_| out.flush())
            .map_err(|_| 5)?;
    }
}
fn main() -> std::process::ExitCode {
    run().err().unwrap_or(0).into()
}

#[test]
fn pronunciation_limits() {
    assert!(override_tokens(b"plain").unwrap().is_empty());
    assert!(override_tokens(b"\t  ").is_err());
    assert_eq!(override_tokens(b"\tfoo   bar ").unwrap().len(), 2);
    for n in [128, 129] {
        let input = format!("\t{}", "a ".repeat(n));
        assert_eq!(override_tokens(input.as_bytes()).is_ok(), n == 128);
    }
}
