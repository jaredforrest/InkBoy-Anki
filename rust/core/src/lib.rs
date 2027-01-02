#![no_std]
#![deny(clashing_extern_declarations)]

#[cfg(any(feature = "app", feature = "menu"))]
mod device_status;
#[cfg(all(
    feature = "app",
    any(
        target_arch = "xtensa",
        feature = "wired-pad",
        feature = "board-power",
        feature = "game-audio"
    )
))]
mod gpio;
#[cfg(any(
    target_arch = "xtensa",
    all(feature = "app", any(feature = "wired-pad", feature = "game-audio"))
))]
pub mod i2c;
#[cfg(all(
    feature = "app",
    any(
        target_arch = "xtensa",
        feature = "power",
        feature = "controller",
        feature = "wired-pad"
    )
))]
mod player_log;
mod target_abi;

#[cfg(all(feature = "app", target_arch = "xtensa"))]
pub mod anki_ui;
pub mod card_layout;
pub mod card_sections;
pub mod card_text;
pub mod collection;
pub mod deck_config;
pub mod deck_wire;
#[cfg(feature = "app")]
pub mod display_config;
#[cfg(feature = "app")]
pub mod display_preset;
#[cfg(feature = "app")]
mod exclusive;
pub mod font;
pub mod frame;
pub mod fsrs;
#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "game-video")))]
pub mod game_video;
pub mod gray_motion;
#[cfg(feature = "app")]
pub mod gray_profile;
#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "gray-ui")))]
pub mod gray_settings_ui;
pub mod journal;
pub mod media;
#[cfg(feature = "menu")]
pub mod menu;
pub mod menu_transfer;
#[cfg(all(feature = "app", target_arch = "xtensa"))]
pub mod player;
#[cfg(feature = "app")]
pub mod player_fps;
#[cfg(feature = "app")]
pub mod preset_json;
#[cfg(feature = "app")]
pub mod preset_store;
#[cfg(feature = "app")]
pub mod preset_ui;
pub mod protobuf;
pub mod review_controls;
pub mod review_record;
#[cfg(feature = "app")]
pub mod save_ui;
pub mod scheduler;
#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "screen-draw")))]
pub mod screen_draw;
#[cfg(feature = "app")]
pub mod settings_ui;
#[cfg(feature = "snapshot")]
pub mod snapshot_vfs;
pub mod study_session;
pub mod study_time;
pub mod sync_client;
pub mod sync_wire;
pub mod template_layout;
pub mod transport_policy;
#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "video-ui")))]
pub mod video_ui;

pub mod local_config;

#[cfg(feature = "app")]
pub mod game_selection;

#[cfg(feature = "app")]
pub mod game_transfer;

#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "game-storage")))]
pub mod game_storage;

#[cfg(all(
    feature = "app",
    any(target_arch = "xtensa", feature = "input-mapping")
))]
pub mod input_mapping;

#[cfg(all(
    feature = "app",
    any(target_arch = "xtensa", feature = "game-checkpoints")
))]
pub mod game_checkpoints;

#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "game-session")))]
pub mod game_session;

#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "wired-pad")))]
pub mod wired_pad;

#[cfg(all(feature = "app", target_arch = "xtensa"))]
pub mod anki_audio;
#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "power")))]
pub mod power;

#[cfg(all(
    feature = "app",
    any(target_arch = "xtensa", feature = "display-drive")
))]
pub mod display_drive;
#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "game-view")))]
pub mod game_view;

#[cfg(all(feature = "app", target_arch = "xtensa"))]
pub mod clock;
pub mod rtc;

#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "epd-present")))]
pub mod epd_present;
pub mod viewport;

#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "controller")))]
pub mod controller;

#[cfg(all(feature = "app", target_arch = "xtensa"))]
pub mod ble_controller;

#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "gray-plan")))]
pub mod gray_plan;

#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "gray-plan")))]
pub mod gray_doses;

#[cfg(all(feature = "app", target_arch = "xtensa"))]
pub mod usb_storage_mode;
#[cfg(all(feature = "app", target_arch = "xtensa"))]
pub mod wifi;

#[cfg(all(
    feature = "app",
    any(target_arch = "xtensa", feature = "input-mapping")
))]
pub mod input_sampling;

#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "board-power")))]
pub mod board_power;

#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "fast-display")))]
pub mod fast_display;

#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "gray-plan")))]
pub mod gray_parallel;

#[cfg(all(
    feature = "app",
    any(target_arch = "xtensa", feature = "gray-recovery")
))]
pub mod gray_recovery;

#[cfg(all(feature = "app", any(target_arch = "xtensa", feature = "game-audio")))]
pub mod game_audio;

#[cfg(any(test, all(target_arch = "xtensa", feature = "app")))]
mod advert;

#[cfg(any(
    test,
    all(feature = "app", feature = "physical-test", target_arch = "xtensa")
))]
mod physical_probe;
