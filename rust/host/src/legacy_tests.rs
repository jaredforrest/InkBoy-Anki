//! Compile the existing C regression fixtures with the same fake hardware.
//! These fixtures follow the corresponding C modules until their Rust ports land.
use crate::{root, run};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
struct Case {
    name: String,
    fixture: String,
    modules: Vec<String>,
    fakes: Vec<String>,
    optimize: String,
    extra_sources: Vec<String>,
    vendor_sources: Vec<String>,
    scenarios: Vec<Vec<String>>,
}

mod compiler;
mod modules;
mod review;

fn checked_test(mut command: Command) -> Result<()> {
    let mut child = command
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(
                status.success(),
                "test command {command:?} failed: {status}"
            );
            return Ok(());
        }
        if started.elapsed() >= Duration::from_secs(120) {
            child.kill()?;
            child.wait()?;
            anyhow::bail!("test command {command:?} timed out");
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn execute(case: &Case, fixtures: &Path, wake_early: Option<u16>) -> Result<()> {
    let root = root();
    let work = tempfile::tempdir()?;
    let executable = compiler::build(case, fixtures, &root, work.path())?;
    let custom;
    let scenarios = if let Some(early) = wake_early.filter(|&n| n > 0) {
        custom = (0..2)
            .flat_map(|mode| {
                (1..=8).map(move |budget| {
                    vec![
                        early.to_string(),
                        mode.to_string(),
                        "4".into(),
                        budget.to_string(),
                    ]
                })
            })
            .collect();
        &custom
    } else {
        &case.scenarios
    };
    for (index, args) in scenarios.iter().enumerate() {
        let scratch = work.path().join(format!("scratch{index}"));
        fs::create_dir(&scratch)?;
        let mut command = Command::new(&executable);
        command
            .args(args)
            .env("ASAN_OPTIONS", "detect_leaks=0")
            .env("HOST_TEST_DIR", scratch);
        checked_test(command)?;
    }
    Ok(())
}

pub fn execute_named(name: &str, wake_early: Option<u16>) -> Result<()> {
    if name == "anki_review_controls" {
        ensure!(
            wake_early.is_none(),
            "wake early applies to game_session_timing only"
        );
        return review::run();
    }
    let fixtures = root().join("rust/host/tests/fixtures");
    let cases: Vec<Case> =
        serde_json::from_str(&fs::read_to_string(fixtures.join("manifest.json"))?)?;
    let case = cases
        .iter()
        .find(|case| case.name == name)
        .with_context(|| format!("unknown regression case {name}"))?;
    if let Some(early) = wake_early {
        ensure!(
            name == "game_session_timing" && early < 1000,
            "wake early applies to game_session_timing and must be 0..999"
        );
    }
    execute(case, &fixtures, wake_early).with_context(|| case.name.clone())
}

/// Compile the host variant of the production FFI archive.
pub fn host_archive(root: &Path) -> Result<PathBuf> {
    build_host_archive(root, std::iter::empty())
}

pub(crate) fn build_host_archive<'a>(
    root: &Path,
    features: impl IntoIterator<Item = &'a str>,
) -> Result<PathBuf> {
    let features = std::iter::once("app").chain(features).collect::<Vec<_>>();
    let target = root.join(format!("target/host-ffi-{}", features.join("-")));
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = Command::new(cargo);
    command
        .current_dir(root)
        .args([
            "build",
            "--locked",
            "--release",
            "-p",
            "inkboy-ffi",
            "--target-dir",
        ])
        .arg(&target);
    command.args(["--features", &features.join(",")]);
    run(&mut command)?;
    Ok(target.join("release/libinkboy_ffi.a"))
}

pub fn export_default_presets(destination: &Path) -> Result<()> {
    let fixtures = root().join("rust/host/tests/fixtures");
    let case = Case {
        name: "export_default_presets".into(),
        fixture: "export_default_presets.c".into(),
        modules: ["display_preset.c", "gray_profile_store.c", "preset_json.c"]
            .map(String::from)
            .to_vec(),
        fakes: Vec::new(),
        optimize: "-O1".into(),
        extra_sources: Vec::new(),
        vendor_sources: vec!["managed_components/espressif__cjson/cJSON/cJSON.c".into()],
        scenarios: vec![vec![
            destination
                .to_str()
                .context("invalid preset directory")?
                .into(),
        ]],
    };
    execute(&case, &fixtures, None)
}
