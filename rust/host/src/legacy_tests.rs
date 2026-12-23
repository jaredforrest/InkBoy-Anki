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
        objects.push(host_archive_with_menu(
            &root,
            menu,
            source.contains("#define INKBOY_GDEM_PLAYER"),
            screen_draw,
            video_ui,
            gray_ui,
            game_video,
            input_mapping,
            game_checkpoints,
            game_storage,
            wired_pad,
            power,
            display_drive,
            game_view,
            epd_present,
            controller,
            gray_plan,
            board_power,
            fast_display,
            gray_recovery,
            game_audio,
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
    host_archive_with_menu(
        root, false, false, false, false, false, false, false, false, false, false, false, false,
        false, false, false, false, false, false, false, false,
    )
}

fn host_archive_with_menu(
    root: &Path,
    menu: bool,
    gdem: bool,
    screen_draw: bool,
    video_ui: bool,
    gray_ui: bool,
    game_video: bool,
    input_mapping: bool,
    game_checkpoints: bool,
    game_storage: bool,
    wired_pad: bool,
    power: bool,
    display_drive: bool,
    game_view: bool,
    epd_present: bool,
    controller: bool,
    gray_plan: bool,
    board_power: bool,
    fast_display: bool,
    gray_recovery: bool,
    game_audio: bool,
) -> Result<PathBuf> {
    let mut features = vec!["app"];
    if menu {
        features.push("menu");
    }
    if gdem {
        features.push("gdem");
    }
    if screen_draw {
        features.push("screen-draw");
    }
    if video_ui {
        features.push("video-ui");
    }
    if gray_ui {
        features.push("gray-ui");
    }
    if game_video {
        features.push("game-video");
    }
    if input_mapping {
        features.push("input-mapping");
    }
    if game_checkpoints {
        features.push("game-checkpoints");
    }
    if game_storage {
        features.push("game-storage");
    }
    if wired_pad {
        features.push("wired-pad");
    }
    if power {
        features.push("power");
    }
    if display_drive {
        features.push("display-drive");
    }
    if game_view {
        features.push("game-view");
    }
    if epd_present {
        features.push("epd-present");
    }
    if controller {
        features.push("controller");
    }
    if gray_plan {
        features.push("gray-plan");
    }
    if board_power {
        features.push("board-power");
    }
    if fast_display {
        features.push("fast-display");
    }
    if gray_recovery {
        features.push("gray-recovery");
    }
    if game_audio {
        features.push("game-audio");
    }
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
