use anyhow::{Context, Result, ensure};
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn run(command: &mut Command) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("starting {command:?}"))?;
    ensure!(status.success(), "{command:?} exited with {status}");
    Ok(())
}
pub mod audio;
pub mod benchmark;
pub mod dependencies;
pub mod flash;
pub mod fonts;
pub mod legacy_tests;
pub mod provision;
pub mod safety;
pub mod serial;
