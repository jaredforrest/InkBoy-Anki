use super::Case;
use anyhow::Result;
use regex::Regex;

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

pub(super) fn discover<'a>(case: &'a Case, source: &str) -> Result<Vec<&'a str>> {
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
    for capture in include.captures_iter(source) {
        for dep in dependencies(capture.get(1).unwrap().as_str()) {
            add(dep);
        }
    }
    Ok(modules)
}

pub(super) fn rust_module(module: &str) -> bool {
    matches!(
        module,
        "latest_frame.c"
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
            | "screen.c"
            | "input.c"
            | "gray_plan.c"
            | "gray_plan_parallel.c"
            | "gray_doses.c"
            | "ws154_power.c"
            | "power.c"
            | "controller.c"
            | "menu_idle.c"
            | "wired_pad.c"
            | "fast_display.c"
            | "gray_recovery.c"
    )
}

pub(super) fn features(case: &Case, source: &str, modules: &[&str]) -> Option<Vec<&'static str>> {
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
    let gray_ui = needs_gray_ui(&case.name);
    let features = [
        ("menu", modules.contains(&"menu.c")),
        (
            "gdem",
            case.name == "display_preset_2" || source.contains("#define INKBOY_GDEM_PLAYER"),
        ),
        ("screen-draw", modules.contains(&"screen_draw.c")),
        ("video-ui", modules.contains(&"video_ui.c")),
        ("gray-ui", gray_ui),
        ("game-video", modules.contains(&"game_video.c")),
        ("input-mapping", input_mapping),
        ("game-checkpoints", game_checkpoints),
        ("game-storage", game_storage),
        ("wired-pad", wired_pad),
        ("power", power),
        ("menu-idle", modules.contains(&"menu_idle.c")),
        ("display-drive", display_drive),
        ("game-view", game_view),
        ("epd-present", epd_present),
        ("screen", modules.contains(&"screen.c")),
        ("controller", controller),
        ("gray-plan", needs_planner(case, modules)),
        ("gray-host-threads", case.name == "gray_parallel_rust"),
        ("board-power", board_power),
        ("fast-display", fast_display),
        ("gray-recovery", gray_recovery),
        ("game-audio", game_audio),
    ];
    let required = features.iter().any(|(name, enabled)| {
        *enabled && !matches!(*name, "gdem" | "gray-ui" | "game-checkpoints")
    });
    if required || modules.iter().any(|module| rust_module(module)) {
        Some(
            features
                .into_iter()
                .filter_map(|(feature, enabled)| enabled.then_some(feature))
                .collect(),
        )
    } else {
        None
    }
}

fn needs_planner(case: &Case, modules: &[&str]) -> bool {
    modules.contains(&"gray_plan.c")
        || case.fakes.iter().any(|fake| fake == "fake_gray_backend.rs")
        || modules.contains(&"gray_doses.c")
        || case.name == "gray_plan_rust"
}

fn needs_gray_ui(name: &str) -> bool {
    matches!(name, "gray_settings_ui" | "gray_adaptive_ui" | "preset_ui")
}
