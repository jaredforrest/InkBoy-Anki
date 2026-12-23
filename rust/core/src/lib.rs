#![no_std]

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
#[cfg(all(feature = "app", target_arch = "xtensa"))]
pub mod player;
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
