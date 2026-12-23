use crate::{root, run};
use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn copy_files(source: &Path, destination: &Path, extension: &str) -> Result<()> {
    for entry in fs::read_dir(source)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == extension) {
            fs::copy(&path, destination.join(path.file_name().unwrap()))?;
        }
    }
    Ok(())
}

fn baseline(root: &Path, revision: &str, name: &str) -> Result<Vec<u8>> {
    for path in [
        format!("main/{name}"),
        format!("components/epd_fast/{name}"),
        format!("components/esp32-ws154/components/epd_fast/{name}"),
    ] {
        let output = Command::new("git")
            .current_dir(root)
            .args(["show", &format!("{revision}:{path}")])
            .output()?;
        if output.status.success() {
            return Ok(output.stdout);
        }
    }
    let reference = Command::new("git")
        .current_dir(root)
        .args(["rev-parse", &format!("{revision}:components/esp32-ws154")])
        .output()?;
    ensure!(
        reference.status.success(),
        "missing display source at {revision}"
    );
    let sha = std::str::from_utf8(&reference.stdout)?.trim();
    let output = Command::new("git")
        .current_dir(root.join("components/esp32-ws154"))
        .args(["show", &format!("{sha}:components/epd_fast/{name}")])
        .output()?;
    ensure!(output.status.success(), "{name} not found at {revision}");
    Ok(output.stdout)
}

fn build(root: &Path, work: &Path, label: &str, source: &Path) -> Result<PathBuf> {
    let exe = work.join(label);
    let cc = std::env::var_os("CC").unwrap_or_else(|| "cc".into());
    run(Command::new(cc)
        .args(["-std=c11", "-D_POSIX_C_SOURCE=200809L", "-O2", "-I"])
        .arg(source)
        .arg(root.join("rust/host/tests/fixtures/gray_plan_bench.c"))
        .arg(source.join("gray_plan.c"))
        .arg(source.join("gray_plan_parallel.c"))
        .arg("-o")
        .arg(&exe))?;
    Ok(exe)
}

pub fn compare(revision: &str) -> Result<()> {
    let root = root();
    let work = tempfile::tempdir()?;
    let old = work.path().join("old-sources");
    let new = work.path().join("new-sources");
    fs::create_dir(&old)?;
    fs::create_dir(&new)?;
    for name in ["gray_plan.c", "gray_plan_parallel.c"] {
        fs::write(old.join(name), baseline(&root, revision, name)?)?;
    }
    let display = root.join("components/esp32-ws154/components/epd_fast");
    copy_files(&display, &new, "c")?;
    for dir in [&old, &new] {
        copy_files(&root.join("main"), dir, "h")?;
        copy_files(&display.join("include"), dir, "h")?;
    }
    let bins = [
        build(&root, work.path(), "old", &old)?,
        build(&root, work.path(), "new", &new)?,
    ];
    let mut results: BTreeMap<(usize, String), Vec<f64>> = BTreeMap::new();
    for _ in 0..5 {
        for (which, exe) in bins.iter().enumerate() {
            let output = Command::new(exe).output()?;
            ensure!(output.status.success(), "benchmark failed");
            for line in std::str::from_utf8(&output.stdout)?.lines() {
                let mut fields = line.split_whitespace();
                let Some(name) = fields.next() else { continue };
                let times = fields
                    .map(str::parse::<f64>)
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                let best = results
                    .entry((which, name.to_owned()))
                    .or_insert_with(|| times.clone());
                for (best, time) in best.iter_mut().zip(times) {
                    *best = best.min(time);
                }
            }
        }
    }
    println!(
        "{:<14}{:<10}{:>14}{:>14}{:>10}",
        "sequence", "pass", "old us/frame", "new us/frame", "speed-up"
    );
    for sequence in [
        "static_sprite",
        "busy",
        "dense",
        "scrolling",
        "dense_nohist",
    ] {
        let past = results
            .get(&(0, sequence.into()))
            .context("old results missing")?;
        let next = results
            .get(&(1, sequence.into()))
            .context("new results missing")?;
        for ((old, new), phase) in past.iter().zip(next).zip(["target", "mask", "complete"]) {
            println!(
                "{sequence:<14}{phase:<10}{old:>14.1}{new:>14.1}{:>9.2}x",
                old / new
            );
        }
    }
    Ok(())
}
