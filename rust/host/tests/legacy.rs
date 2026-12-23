use inkboy_tools::legacy_tests::execute_named;

macro_rules! case {
    ($name:ident) => {
        #[test]
        fn $name() {
            execute_named(stringify!($name), None).unwrap();
        }
    };
}

case!(anki_review_controls);
case!(controller);
case!(display_preset);
case!(display_preset_2);
case!(fast_display_dithered);
case!(fast_display_grayscale);
case!(game_audio_rust);
case!(game_session_autosave);
case!(game_session_checkpoints);
case!(game_session_loading);
case!(game_session_recovery);
case!(game_session_slots);
case!(game_session_timing);
case!(game_storage);
case!(game_view_rust);
case!(gray_adaptive_ui);
case!(gray_adaptive_backend);
case!(gray_profile);
case!(gray_plan_rust);
case!(gray_parallel_rust);
case!(gray_recovery_rust);
case!(gray_settings_ui);
case!(hardware_input);
case!(input);
case!(menu);
case!(menu_idle);
case!(menu_layout);
case!(orientation);
case!(player_fps);
case!(power);
case!(preset_json);
case!(preset_store);
case!(preset_ui);
case!(save_ui);
case!(settings_ui);
case!(standard_display);
case!(video_settings);
case!(wired_pad);

#[test]
fn latest_frame() {
    let root = inkboy_tools::root();
    let work = tempfile::tempdir().unwrap();
    let binary = work.path().join("frame-test");
    let archive = inkboy_tools::legacy_tests::host_archive(&root).unwrap();
    let cc = std::env::var_os("CC").unwrap_or_else(|| "cc".into());
    inkboy_tools::run(
        std::process::Command::new(cc)
            .args([
                "-std=c11",
                "-O2",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-fsanitize=address,undefined",
                "-pthread",
                "-Wl,--gc-sections",
            ])
            .arg(format!("-I{}", root.join("main").display()))
            .arg(format!(
                "-I{}",
                root.join("components/esp32-gameboy/src/gb_core").display()
            ))
            .arg(root.join("rust/host/tests/fixtures/latest_frame.c"))
            .arg(archive)
            .args(["-lm", "-ldl", "-o"])
            .arg(&binary),
    )
    .unwrap();
    inkboy_tools::run(&mut std::process::Command::new(binary)).unwrap();
}

#[test]
fn default_presets() {
    let work = tempfile::tempdir().unwrap();
    let root = inkboy_tools::root().join("presets");
    inkboy_tools::legacy_tests::export_default_presets(work.path()).unwrap();
    for mode in ["dithered", "grayscale"] {
        let path = format!("{mode}/default.json");
        assert_eq!(
            std::fs::read(work.path().join(&path)).unwrap(),
            std::fs::read(root.join(path)).unwrap()
        );
    }
    let mut entries: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|name| name != ".DS_Store")
        .collect();
    entries.sort();
    assert_eq!(entries, ["README.md", "dithered", "grayscale"]);
}

#[test]
fn video_fast() {
    let root = inkboy_tools::root();
    let work = tempfile::tempdir().unwrap();
    let binary = work.path().join("video-test");
    let cc = std::env::var_os("CC").unwrap_or_else(|| "cc".into());
    inkboy_tools::run(
        std::process::Command::new(cc)
            .args([
                "-O2",
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-fsanitize=address,undefined",
            ])
            .arg(format!(
                "-I{}",
                root.join("components/esp32-gameboy/src/gb_core").display()
            ))
            .arg(root.join("rust/host/tests/fixtures/video_fast.c"))
            .arg(root.join("components/esp32-gameboy/src/gb_core/gb_video.c"))
            .arg("-o")
            .arg(&binary),
    )
    .unwrap();
    inkboy_tools::run(&mut std::process::Command::new(binary)).unwrap();
}
