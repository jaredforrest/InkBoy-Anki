use super::*;
fn roundtrip(mask: u32, n: u32) {
    let v = GameVideo {
        overrides: mask,
        mode: n % 3,
        border: n,
        graphics: n,
        scene_refresh: n & 1 != 0,
    };
    let mut out = GameVideo::default();
    let mut json = [0; 512];
    let mut len = 0;
    // SAFETY: The JSON output spans the advertised capacity and decode uses a separate struct.
    unsafe {
        assert!(game_video_encode(
            &v,
            json.as_mut_ptr(),
            json.len(),
            &mut len
        ));
        assert!(game_video_decode(json.as_ptr().cast(), len, &mut out));
        assert!(!game_video_encode(&v, json.as_mut_ptr(), len, &mut len));
    }
    assert_eq!(out.overrides, mask);
    assert!(mask & 1 == 0 || out.mode == v.mode);
    assert!(mask & 2 == 0 || out.border == v.border);
    assert!(mask & 4 == 0 || out.graphics == v.graphics);
    assert!(mask & 8 == 0 || out.scene_refresh == v.scene_refresh);
}
pub fn run() {
    for mask in 1..16 {
        for n in 0..4 {
            roundtrip(mask, n);
        }
    }
    let mut v = GameVideo::default();
    assert_eq!(unsafe { game_video_load(entry(), &mut v) }, 0);
    assert_eq!(v.overrides, 0);
    for text in [
        "",
        "{ not json",
        "{}",
        r#"{"format":"other"}"#,
        "[1]",
        r#"{"format":"inkboy-video-v1","graphics":"ultra"}"#,
        r#"{"format":"inkboy-video-v1","mode":1}"#,
        r#"{"format":"inkboy-video-v1","border":"fill","scene_refresh":"yes"}"#,
    ] {
        fs::write("zelda.gb.video", text).unwrap();
        v.overrides = 15;
        assert_ne!(unsafe { game_video_load(entry(), &mut v) }, 0);
        assert_eq!(v.overrides, 0);
    }
    fs::write(
        "zelda.gb.video",
        r#"{"format":"inkboy-video-v1","graphics":"performance","later":3}"#,
    )
    .unwrap();
    assert_eq!(unsafe { game_video_load(entry(), &mut v) }, 0);
    assert_eq!((v.overrides, v.graphics), (4, 2));
    load(false);
    // SAFETY: Simulate card removal between video operations on this fixture thread.
    unsafe {
        fake_storage.mount_error = -1;
    }
    play(
        include_str!("video/game_without_card.tsv"),
        video_ui_open_game,
    );
    assert_eq!(unsafe { fake_menu_notices }, 1);
    // SAFETY: Restore the simulated card before the next synchronous file operation.
    unsafe {
        fake_storage.mount_error = 0;
        host_nvs_set_error = -1;
    }
    play(include_str!("video/failed_global.tsv"), video_ui_open);
    assert_eq!(unsafe { fake_menu_notices }, 4);
}
