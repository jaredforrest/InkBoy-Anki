use crate::{root, run};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};

const SQLITE_URL: &str = "https://www.sqlite.org/2025/sqlite-amalgamation-3500400.zip";
const SQLITE_SHA256: &str = "1d3049dd0f830a025a53105fc79fd2ab9431aea99e137809d064d8ee8356b032";
const ZSTD_COMMIT: &str = "f8745da6ff1ad1e7bab384bd1f9d742439278e99";

fn copy_contents(source: &Path, destination: &Path) -> Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_contents(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn sqlite_source(work: &Path) -> Result<std::path::PathBuf> {
    let archive = work.join("sqlite.zip");
    run(Command::new("curl")
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            SQLITE_URL,
            "--output",
        ])
        .arg(&archive))?;
    ensure!(
        format!("{:x}", Sha256::digest(fs::read(&archive)?)) == SQLITE_SHA256,
        "SQLite SHA-256 mismatch"
    );
    let sqlite = work.join("sqlite");
    fs::create_dir(&sqlite)?;
    for name in ["sqlite3.c", "sqlite3.h"] {
        let output = Command::new("unzip")
            .arg("-p")
            .arg(&archive)
            .arg(format!("sqlite-amalgamation-3500400/{name}"))
            .output()?;
        ensure!(
            output.status.success() && !output.stdout.is_empty(),
            "SQLite archive is missing {name}"
        );
        fs::write(sqlite.join(name), output.stdout)?;
    }
    Ok(sqlite)
}
fn zstd_source(work: &Path) -> Result<std::path::PathBuf> {
    let repo = work.join("zstd");
    run(Command::new("git")
        .args([
            "clone",
            "--depth",
            "1",
            "--branch",
            "v1.5.7",
            "https://github.com/facebook/zstd.git",
        ])
        .arg(&repo))?;
    let revision = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["rev-parse", "HEAD"])
        .output()?;
    ensure!(
        revision.status.success() && std::str::from_utf8(&revision.stdout)?.trim() == ZSTD_COMMIT,
        "Zstandard commit mismatch"
    );
    Ok(repo)
}
pub fn fetch(destination: Option<&Path>) -> Result<()> {
    let standard = root().join("standalone/vendor");
    let destination = destination.unwrap_or(&standard);
    let work = tempfile::tempdir()?;
    let sqlite = sqlite_source(work.path())?;
    let repo = zstd_source(work.path())?;
    copy_contents(&sqlite, &destination.join("sqlite"))?;
    let zstd = destination.join("zstd");
    fs::create_dir_all(&zstd)?;
    for folder in ["common", "compress", "decompress"] {
        copy_contents(&repo.join("lib").join(folder), &zstd.join(folder))?;
    }
    for name in ["zstd.h", "zstd_errors.h"] {
        fs::copy(repo.join("lib").join(name), zstd.join(name))?;
    }
    fs::copy(repo.join("LICENSE"), zstd.join("LICENSE"))?;
    println!("Pinned SQLite 3.50.4 and Zstandard 1.5.7 sources ready.");
    Ok(())
}
