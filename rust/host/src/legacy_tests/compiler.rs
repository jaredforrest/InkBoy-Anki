use super::{Case, modules};
use crate::run;
use anyhow::{Context, Result, ensure};
use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn resolve(dirs: &[PathBuf], file: &str) -> Result<PathBuf> {
    dirs.iter()
        .map(|d| d.join(file))
        .find(|p| p.is_file())
        .with_context(|| format!("missing test source {file}"))
}

fn flags(case: &Case, root: &Path, fixtures: &Path) -> Vec<String> {
    let app_fakes = root.join("tools/host_fakes");
    let module_path = root.join("components/esp32-ws154");
    let module_fakes = module_path.join("tests/host_fakes");
    let module = module_path.join("components");
    let includes = [
        app_fakes.clone(),
        root.join("main"),
        module.join("ssd1681_fast"),
        module.join("ssd1681_fast/include"),
        module.join("epd_fast"),
        module.join("epd_fast/include"),
        module.join("game_audio"),
        module.join("game_audio/include"),
        module.join("ws154_pins/include"),
        module.join("ws154_power/include"),
        root.join("components/ble_gamepad/include"),
        root.join("components/esp32-gameboy/include"),
        root.join("components/esp32-gameboy/src/gb_core"),
        root.join("components/esp32-gameboy/src/storage"),
        root.join("managed_components/espressif__cjson/cJSON"),
        module_fakes.clone(),
        fixtures.join("support"),
    ];
    let mut common = vec![
        "-std=c11".to_owned(),
        "-D_DEFAULT_SOURCE".into(),
        "-fsanitize=address,undefined".into(),
        case.optimize.clone(),
    ];
    if case.name == "gray_parallel_rust" {
        common.push("-DGRAY_PLAN_PARALLEL_HOST_THREADS".into());
    }
    common.extend(includes.iter().map(|p| format!("-I{}", p.display())));
    common
}

fn vendor(
    case: &Case,
    cc: &OsStr,
    root: &Path,
    work: &Path,
    common: &[String],
) -> Result<Vec<PathBuf>> {
    let mut objects = Vec::new();
    for (index, source) in case.vendor_sources.iter().enumerate() {
        let source = root.join(source);
        ensure!(
            source.exists(),
            "missing {}: run idf.py reconfigure",
            source.display()
        );
        let object = work.join(format!("vendor-{index}.o"));
        run(Command::new(cc)
            .args(common)
            .args(["-w", "-c"])
            .arg(source)
            .arg("-o")
            .arg(&object))?;
        objects.push(object);
    }
    Ok(objects)
}

fn sources(case: &Case, root: &Path, fixture: PathBuf, modules: &[&str]) -> Result<Vec<PathBuf>> {
    let app_fakes = root.join("tools/host_fakes");
    let module_path = root.join("components/esp32-ws154");
    let module_fakes = module_path.join("tests/host_fakes");
    let module = module_path.join("components");
    let default_fakes = [
        "host_gpio.c",
        "host_heap.c",
        "host_log.c",
        "host_nvs.c",
        "host_reset.c",
        "host_rtos.c",
        "host_spi.c",
        "host_ssd1681.c",
        "fake_usb_detect.c",
        "fake_wired.rs",
    ];
    let mut sources = vec![fixture];
    let module_dirs = [
        root.join("main"),
        module.join("epd_fast"),
        module.join("game_audio"),
        module.join("ws154_power"),
    ];
    for &module in modules {
        if !modules::rust_module(module) {
            sources.push(resolve(&module_dirs, module)?);
        }
    }
    let game_audio = modules.contains(&"game_audio_sdk.c");
    for fake in default_fakes
        .into_iter()
        .filter(|fake| !game_audio || *fake != "fake_wired.rs")
        .chain(case.fakes.iter().map(String::as_str))
    {
        sources.push(resolve(&[app_fakes.clone(), module_fakes.clone()], fake)?);
    }
    sources.extend(case.extra_sources.iter().map(|s| root.join(s)));
    Ok(sources)
}

pub(super) fn build(case: &Case, fixtures: &Path, root: &Path, work: &Path) -> Result<PathBuf> {
    let source = fs::read_to_string(fixtures.join(&case.fixture))?;
    let fixture = if case.fixture.ends_with(".rs") {
        fixtures.join(&case.fixture)
    } else {
        let path = work.join("test.c");
        fs::write(&path, &source)?;
        path
    };
    let mut common = flags(case, root, fixtures);
    let cc = std::env::var_os("CC").unwrap_or_else(|| "cc".into());
    let mut objects = vendor(case, &cc, root, work, &common)?;
    let modules = modules::discover(case, &source)?;
    if !modules.contains(&"game_audio_sdk.c") {
        objects.push(super::fixture_archive::weak_stubs(root, work)?);
    }
    let mut sources = sources(case, root, fixture, &modules)?;
    reference(case, root, &mut common, &mut sources);
    let features = modules::features(case, &source, &modules);
    objects.extend(super::fixture_archive::compile(
        &mut sources,
        work,
        root,
        features,
    )?);
    let executable = work.join("test");
    run(Command::new(&cc)
        .args(&common)
        .args([
            "-Wall",
            "-Wextra",
            "-Werror",
            "-Wno-error=format-truncation",
        ])
        .args(sources)
        .args(objects)
        .arg("-o")
        .arg(&executable)
        .args(["-lm", "-ldl", "-pthread", "-Wl,--gc-sections"]))?;
    Ok(executable)
}

/// Keep the pinned upstream C implementations as independent oracles for
/// the Rust ports, and instrument them with the same sanitizers as the fakes.
fn reference(case: &Case, root: &Path, common: &mut Vec<String>, sources: &mut Vec<PathBuf>) {
    let (module, functions): (&str, &[&str]) = match case.name.as_str() {
        "gray_plan_rust" => (
            "gray_plan",
            &[
                "seed",
                "target",
                "masks",
                "prepare",
                "prepare_pair",
                "complete",
                "complete_pair",
            ],
        ),
        "gray_recovery_rust" => ("gray_recovery", &["create", "frame", "destroy"]),
        _ => return,
    };
    sources.push(root.join(format!(
        "components/esp32-ws154/components/epd_fast/{module}.c"
    )));
    common.extend(
        functions
            .iter()
            .map(|name| format!("-D{module}_{name}=reference_{name}")),
    );
}
