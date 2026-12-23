//! Compile the existing C regression fixtures with the same fake hardware.
//! These fixtures follow the corresponding C modules until their Rust ports land.
use crate::{root, run};
use anyhow::{Context, Result, ensure};
use regex::Regex;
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

fn resolve(dirs: &[PathBuf], file: &str) -> Result<PathBuf> {
    dirs.iter()
        .map(|d| d.join(file))
        .find(|p| p.is_file())
        .with_context(|| format!("missing test source {file}"))
}

fn dependencies(module: &str) -> &'static [&'static str] {
    match module {
        "fast_display.c" => &["gray_doses.c"],
        "game_session.c" => &[
            "orientation.c",
            "display_preset.c",
            "gray_profile_store.c",
            "gray_recovery.c",
            "save_ui.c",
        ],
        "screen.c" => &["epd_present.c"],
        "screen_draw.c"
        | "gray_motion.c"
        | "save_ui.c"
        | "gray_profile_store.c"
        | "display_config.c"
        | "game_video.c"
        | "display_preset.c"
        | "preset_json.c"
        | "preset_store.c"
        | "preset_ui.c"
        | "video_ui.c" => &["orientation.c"],
        "settings_ui.c" => &["orientation.c", "video_ui.c"],
        "menu_idle.c" => &["ws154_power.c", "wired_pad.c"],
        "power.c" => &["ws154_power.c"],
        "input.c" | "controller.c" => &["wired_pad.c"],
        _ => &[],
    }
}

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
    ];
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
        "host_app_stubs.c",
        "fake_wired.c",
    ];
    let source = fs::read_to_string(fixtures.join(&case.fixture))?;
    let fixture = work.path().join("test.c");
    fs::write(&fixture, &source)?;
    let include = Regex::new(r#"(?m)^#include "(\w+\.c)""#)?;
    let mut modules = Vec::new();
    let mut add = |name| {
        if !modules.contains(&name) {
            modules.push(name);
        }
    };
    for name in &case.modules {
        add(name.as_str());
        for dep in dependencies(name) {
            add(dep);
        }
    }
    for capture in include.captures_iter(&source) {
        for dep in dependencies(capture.get(1).unwrap().as_str()) {
            add(dep);
        }
    }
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
    let cc = std::env::var_os("CC").unwrap_or_else(|| "cc".into());
    let mut objects = Vec::new();
    for (index, source) in case.vendor_sources.iter().enumerate() {
        let source = root.join(source);
        ensure!(
            source.exists(),
            "missing {}: run idf.py reconfigure",
            source.display()
        );
        let object = work.path().join(format!("vendor-{index}.o"));
        run(Command::new(&cc)
            .args(&common)
            .args(["-w", "-c"])
            .arg(source)
            .arg("-o")
            .arg(&object))?;
        objects.push(object);
    }
    let mut sources = vec![fixture];
    let module_dirs = [
        root.join("main"),
        module.join("epd_fast"),
        module.join("game_audio"),
        module.join("ws154_power"),
    ];
    let input_mapping = modules.contains(&"input.c");
    let game_checkpoints =
        source.contains("#include \"game_session.c\"") || modules.contains(&"game_session.c");
    let game_storage = case.name == "game_storage";
    let wired_pad = modules.contains(&"wired_pad.c");
    let power = modules.contains(&"power.c");
    let board_power = modules.contains(&"ws154_power.c");
    let display_drive = modules.contains(&"drive_counters.c");
    let game_view = modules.contains(&"game_view.c");
    let epd_present = modules.contains(&"epd_present.c");
    let controller = modules.contains(&"controller.c");
    let gray_recovery = modules.contains(&"gray_recovery.c") || case.name == "gray_recovery_rust";
    let fast_display = modules.contains(&"fast_display.c") || case.name == "fast_display_dithered";
    let game_audio = modules.contains(&"game_audio_sdk.c");
    let gray_plan = modules.contains(&"gray_plan.c")
        || modules.contains(&"gray_doses.c")
        || case.name == "gray_plan_rust";
    let mut rust = input_mapping
        || game_storage
        || wired_pad
        || power
        || display_drive
        || game_view
        || epd_present
        || controller
        || gray_plan
        || board_power
        || fast_display
        || gray_recovery
        || game_audio;
    let mut menu = false;
    let mut screen_draw = false;
    let mut video_ui = false;
    let gray_ui = source.contains("#include \"gray_settings_ui.c\"")
        || modules.contains(&"gray_settings_ui.c");
    let game_video = modules.contains(&"game_video.c");
    for module in modules {
        if matches!(
            module,
            "anki_review_controls.c"
                | "latest_frame.c"
                | "orientation.c"
                | "menu.c"
                | "gray_motion.c"
                | "save_ui.c"
                | "gray_profile_store.c"
                | "display_config.c"
                | "screen_draw.c"
                | "game_video.c"
                | "display_preset.c"
                | "preset_json.c"
                | "preset_store.c"
                | "preset_ui.c"
                | "settings_ui.c"
                | "video_ui.c"
                | "drive_counters.c"
                | "game_view.c"
                | "epd_present.c"
                | "gray_plan.c"
                | "gray_doses.c"
                | "ws154_power.c"
                | "fast_display.c"
                | "gray_recovery.c"
        ) {
            rust = true;
            menu |= module == "menu.c";
            screen_draw |= module == "screen_draw.c";
            video_ui |= module == "video_ui.c";
        } else {
            sources.push(resolve(&module_dirs, module)?);
        }
    }
    if rust {
        let features = [
            ("menu", menu),
            ("gdem", source.contains("#define INKBOY_GDEM_PLAYER")),
            ("screen-draw", screen_draw),
            ("video-ui", video_ui),
            ("gray-ui", gray_ui),
            ("game-video", game_video),
            ("input-mapping", input_mapping),
            ("game-checkpoints", game_checkpoints),
            ("game-storage", game_storage),
            ("wired-pad", wired_pad),
            ("power", power),
            ("display-drive", display_drive),
            ("game-view", game_view),
            ("epd-present", epd_present),
            ("controller", controller),
            ("gray-plan", gray_plan),
            ("board-power", board_power),
            ("fast-display", fast_display),
            ("gray-recovery", gray_recovery),
            ("game-audio", game_audio),
        ];
        objects.push(build_host_archive(
            &root,
            features
                .into_iter()
                .filter_map(|(feature, enabled)| enabled.then_some(feature)),
        )?);
    }
    for fake in default_fakes
        .into_iter()
        .filter(|fake| !game_audio || !matches!(*fake, "fake_wired.c" | "host_app_stubs.c"))
        .chain(case.fakes.iter().map(String::as_str))
    {
        sources.push(resolve(&[app_fakes.clone(), module_fakes.clone()], fake)?);
    }
    sources.extend(case.extra_sources.iter().map(|s| root.join(s)));
    let executable = work.path().join("test");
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
