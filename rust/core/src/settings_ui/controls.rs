use super::{
    CStr, Label, Relaxed, SOUND, VOLUME, Write, choose, controller_needs_restart,
    controller_running, controller_saved, controller_select, controller_transport,
    display_config_get, display_config_set, game_audio_set_enabled, game_audio_set_volume,
    input_remap, log, menu_confirm, notice, power_restart, ptr, save, screen_close, screen_failed,
    volume_db,
};

fn select_transport(connections: [&CStr; 3]) -> bool {
    // SAFETY: the saved transport accessor reads the atomic preference and normalizes its index.
    let mut transport = unsafe { controller_saved() };
    let items = connections.map(CStr::as_ptr);
    // SAFETY: the three connection names are C literals and no direction output is requested.
    let choice = unsafe { choose(c"CONNECTION", &items, &mut transport, ptr::null_mut()) };
    // SAFETY: the menu samples atomic transport and run state only after the chooser returns.
    if choice < 0
        || unsafe {
            choice as u32 == controller_saved()
                && choice as u32 == controller_transport()
                && controller_running()
        }
    {
        return true;
    }
    if choice == 1
        // SAFETY: all three USB confirmation labels are static and the connection chooser has returned.
        && !unsafe {
            menu_confirm(
                c"USB CONTROLLER".as_ptr(),
                c"HOLD BOTH BUTTONS FOR SERIAL".as_ptr(),
                c"USE USB".as_ptr(),
            )
        }
    {
        return true;
    }
    // SAFETY: a nonnegative choice indexes the three supported connection modes.
    if unsafe { controller_needs_restart(choice as u32) } {
        // SAFETY: restart receives the selected transport on the foreground task after confirmation.
        unsafe {
            power_restart(choice as u32);
        }
        return true;
    }
    // SAFETY: the modal chooser released its frame and the settings task still owns the panel.
    if !unsafe { screen_close() } {
        return false;
    }
    // SAFETY: the panel is closed and the foreground task serializes transport changes.
    if unsafe { controller_select(choice as u32) } != 0 {
        notice(
            c"CONTROLLER ERROR",
            c"COULD NOT SWITCH CONTROLLER",
            // SAFETY: the switch attempt has returned. The status query only loads task state.
            if unsafe { controller_running() } {
                c"PREVIOUS CONTROLLER KEPT"
            } else {
                c"CHOOSE ONE AGAIN"
            },
        );
    }
    true
}

pub(super) fn controller_settings() {
    let connections = [c"BLUETOOTH", c"USB", c"WIRED"];
    let mut selected = 0;
    while !screen_failed() {
        // SAFETY: saved returns an atomic preference normalized to a known transport.
        let saved = unsafe { controller_saved() };
        let mut connection = Label::new();
        let _ = write!(
            connection,
            "CONNECTION: {}",
            connections
                .get(saved as usize)
                .unwrap_or(&c"BLUETOOTH")
                .to_str()
                .unwrap_or("")
        );
        let items = [connection.ptr(), c"MAP BUTTONS".as_ptr()];
        // SAFETY: connection remains terminated and live alongside the static button label.
        let choice = unsafe { choose(c"CONTROLLER", &items, &mut selected, ptr::null_mut()) };
        if choice < 0 {
            return;
        }
        if choice == 1 {
            // SAFETY: the chooser returned before remapping takes control of input and screen services.
            unsafe {
                input_remap();
            }
            continue;
        }
        if !select_transport(connections) {
            return;
        }
    }
}
pub(super) fn sound_settings() {
    let mut selected = 0;
    while !screen_failed() {
        let sound = SOUND.load(Relaxed);
        let volume = VOLUME.load(Relaxed);
        let mut label = Label::new();
        let _ = write!(label, "GAME SOUND: {}", if sound { "ON" } else { "OFF" });
        let mut level = Label::new();
        let _ = write!(level, "VOLUME: {volume}");
        let items = [label.ptr(), level.ptr()];
        let mut direction = 1;
        // SAFETY: both formatted labels and the separate direction output stay local to this interaction.
        let choice = unsafe { choose(c"SOUND", &items, &mut selected, &mut direction) };
        if choice < 0 {
            return;
        }
        if choice == 0 {
            if !save(c"sound", u8::from(!sound), u8::from(sound)) {
                notice(
                    c"SETTINGS ERROR",
                    c"COULD NOT SAVE SETTING",
                    c"PREVIOUS VALUE KEPT",
                );
            } else {
                // SAFETY: the settings task passes the persisted boolean by value to the audio service.
                unsafe {
                    SOUND.store(!sound, Relaxed);
                    game_audio_set_enabled(SOUND.load(Relaxed));
                }
            }
            continue;
        }
        let next = if direction < 0 {
            volume.saturating_sub(1).max(1)
        } else {
            volume.saturating_add(1).min(10)
        };
        if next == volume {
            continue;
        }
        if !save(c"volume", next, volume) {
            notice(
                c"SETTINGS ERROR",
                c"COULD NOT SAVE VOLUME",
                c"PREVIOUS VALUE KEPT",
            );
        } else {
            // SAFETY: the persisted level is clamped to 1..=10 before conversion to a finite gain.
            unsafe {
                VOLUME.store(next, Relaxed);
                game_audio_set_volume(volume_db(next));
            }
            log(c"PLAYER_VOLUME,level", next as u32);
        }
    }
}
pub(super) fn fps_settings() {
    let mut selected = 0;
    while !screen_failed() {
        let mut config = display_config_get();
        let mut label = Label::new();
        let _ = write!(
            label,
            "SHOW FPS: {}",
            if config.show_fps { "ON" } else { "OFF" }
        );
        // SAFETY: the FPS label owns its trailing NUL through the synchronous call.
        if unsafe { choose(c"FPS", &[label.ptr()], &mut selected, ptr::null_mut()) } < 0 {
            return;
        }
        if !save(
            c"show_fps",
            u8::from(!config.show_fps),
            u8::from(config.show_fps),
        ) {
            notice(
                c"SETTINGS ERROR",
                c"COULD NOT SAVE SETTING",
                c"PREVIOUS VALUE KEPT",
            );
        } else {
            config.show_fps = !config.show_fps;
            // SAFETY: the foreground display owner passes a complete local snapshot copied by the setter.
            unsafe {
                display_config_set(&config);
            }
        }
    }
}
