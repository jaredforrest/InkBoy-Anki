use super::{
    GameVideo, Label, Setting, Write, choose, display_config, game_session_name,
    game_session_set_video, menu_select_rows, notice, ptr, rows, screen_failed, text,
};

fn save_game(video: &GameVideo) {
    // SAFETY: the session saves and copies this initialized override before returning to the menu.
    if unsafe { game_session_set_video(video) } != 0 {
        notice(c"COULD NOT SAVE TO THE CARD", c"PREVIOUS VALUE KEPT");
    }
}
fn change_game(setting: Setting) {
    let global = display_config::display_config_get();
    let config = display_config::display_config_for_game();
    let mut video = display_config::display_config_game_video();
    let mut inherit = Label::new();
    let _ = write!(
        inherit,
        "GLOBAL: {}",
        text(setting.label(setting.value(&global)))
    );
    let mut items = [ptr::null(); 5];
    items[0] = inherit.ptr();
    let count = setting.choices(&global);
    for i in 0..count {
        items[i + 1] = setting.label(i as u32).as_ptr();
    }
    let mut selected = if video.overrides & setting.flag != 0 {
        setting.value(&config) + 1
    } else {
        0
    };
    // SAFETY: inherit owns the first string and the remaining choices use static profile names.
    let choice = unsafe {
        choose(
            setting.title,
            &items[..count + 1],
            &mut selected,
            ptr::null_mut(),
        )
    };
    if choice < 0 {
        return;
    }
    if choice == 0 {
        video.overrides &= !setting.flag;
    } else {
        let mut next = config;
        setting.assign(&mut next, choice as u32 - 1);
        video = GameVideo {
            overrides: video.overrides | setting.flag,
            mode: next.mode,
            border: next.border,
            graphics: next.graphics,
            scene_refresh: next.scene_refresh,
        };
    }
    save_game(&video);
}
#[unsafe(no_mangle)]
pub extern "C" fn video_ui_open_game() {
    let mut selected = 0;
    while !screen_failed() {
        let config = display_config::display_config_for_game();
        let overrides = display_config::display_config_game_video().overrides;
        let (rows, count) = rows(&config);
        let mut labels: [Label; 4] = core::array::from_fn(|_| Label::new());
        let mut items = [ptr::null(); 5];
        for i in 0..count {
            let _ = write!(
                labels[i],
                "{}: {}{}",
                text(rows[i].name),
                text(rows[i].label(rows[i].value(&config))),
                if overrides & rows[i].flag != 0 {
                    " *"
                } else {
                    ""
                }
            );
            items[i] = labels[i].ptr();
        }
        items[count] = c"USE GLOBAL SETTINGS".as_ptr();
        // SAFETY: the paused game keeps its catalog name stable. The menu
        // receives count local labels plus one literal only when overrides exist.
        let choice = unsafe {
            menu_select_rows(
                c"VIDEO SETTINGS".as_ptr(),
                game_session_name(),
                crate::menu_transfer::MenuRows::prefix(
                    items.as_ptr(),
                    count as u32 + u32::from(overrides != 0),
                ),
                &mut selected,
                ptr::null_mut(),
            )
        };
        if choice < 0 {
            return;
        }
        if (choice as usize) < count {
            change_game(rows[choice as usize]);
            continue;
        }
        save_game(&GameVideo::default());
        selected = 0;
    }
}
