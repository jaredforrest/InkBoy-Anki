use crate::run;
use anyhow::{Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Link the same production modules as inkboy-ffi into one staticlib with
/// the Rust test callbacks. Two separate staticlibs would duplicate std.
pub(crate) fn compile(
    sources: &mut Vec<PathBuf>,
    work: &Path,
    root: &Path,
    features: Option<Vec<&str>>,
) -> Result<Option<PathBuf>> {
    let mut modules = String::new();
    for path in sources.iter() {
        if path.extension().is_some_and(|ext| ext == "rs") {
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .context("invalid fixture name")?;
            modules.push_str(&format!("#[path = {path:?}] mod {name};\n"));
        }
    }
    if modules.is_empty() {
        return features
            .map(|f| super::build_host_archive(root, f))
            .transpose();
    }
    sources.retain(|path| path.extension().is_none_or(|ext| ext != "rs"));
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let mut command = Command::new(rustc);
    if let Some(features) = features {
        let target = build_core(root, features)?;
        modules.push_str("pub use inkboy_core as firmware;\n");
        command
            .arg("--extern")
            .arg(format!(
                "inkboy_core={}",
                target.join("libinkboy_core.rlib").display()
            ))
            .arg("-L")
            .arg(format!("dependency={}", target.join("deps").display()));
    }
    let source = work.join("callbacks.rs");
    fs::write(&source, modules)?;
    let archive = work.join("libcallbacks.a");
    run(command
        .args([
            "--edition=2024",
            "--crate-type=staticlib",
            "-Dwarnings",
            "-Cpanic=abort",
            "-Ccodegen-units=1",
            "-Clto",
            "-Copt-level=2",
        ])
        .arg(source)
        .arg("-o")
        .arg(&archive))?;
    Ok(Some(archive))
}

fn build_core(root: &Path, features: Vec<&str>) -> Result<PathBuf> {
    let features = ["app", "snapshot"]
        .into_iter()
        .chain(features)
        .collect::<Vec<_>>();
    let target = root.join(format!("target/host-ffi-{}", features.join("-")));
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    run(Command::new(cargo)
        // rustc below resolves transitive rlibs under this isolated target.
        .env("CARGO_BUILD_BUILD_DIR", &target)
        .current_dir(root)
        .args([
            "build",
            "--locked",
            "--release",
            "-p",
            "inkboy-core",
            "--target-dir",
        ])
        .arg(&target)
        .args(["--features", &features.join(",")]))
    .context("building host fixture dependencies")?;
    Ok(target.join("release"))
}

/// Stable Rust has no weak linkage attribute. Only weaken the isolated stub
/// object, never the fixture or production library.
pub(super) fn weak_stubs(root: &Path, work: &Path) -> Result<PathBuf> {
    let source = root.join("tools/host_fakes/host_app_stubs.rs");
    let object = work.join("host_app_stubs.o");
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    run(Command::new(rustc)
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "--emit=obj",
            "-Dwarnings",
            "-Cpanic=abort",
            "-O",
        ])
        .arg(source)
        .arg("-o")
        .arg(&object))?;
    let objcopy = std::env::var_os("OBJCOPY").unwrap_or_else(|| "objcopy".into());
    run(Command::new(objcopy).arg("--weaken").arg(&object))?;
    Ok(object)
}
