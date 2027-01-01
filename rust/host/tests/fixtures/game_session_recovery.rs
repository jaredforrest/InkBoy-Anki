#[path = "support/session_display.rs"]
mod display;
#[path = "support/panel.rs"]
mod panel;
use crate::{
    fake_gb_emulator::{fake_gb, fake_gb_reset},
    fake_input::fake_input_boot_event,
};
use display::*;
use inkboy_core::{
    display_config::*,
    display_preset::display_preset_load_active,
    game_session::{fixtures::*, game_session_play},
};
use panel::*;
static mut ORIGIN: i64 = 0;
static mut RELOADS: u32 = 0;
unsafe extern "C" {
    static mut host_heap_fail_hook: Option<extern "C" fn(usize, u32) -> bool>;
}
#[unsafe(no_mangle)]
extern "C" fn gray_settings_ui_load() {
    // SAFETY: Reloads are counted synchronously by the sole fake display callback.
    unsafe { RELOADS += 1 }
}
extern "C" fn boot() -> u32 {
    // Pan for one second, then animate a small sprite until the third second.
    // SAFETY: The boot callback reads the same virtual clock that established ORIGIN.
    unsafe {
        let t = host_clock_us - ORIGIN;
        let step = (t / 40000).min(25) as usize;
        for y in 0..144 {
            for b in 0..40 {
                fake_gb.pixels[y * 40 + b] = if ((b + step) / 4 + y / 16) & 1 != 0 {
                    0x55
                } else {
                    0xaa
                };
            }
        }
        if t < 3_000_000 {
            for y in 64..80 {
                for b in 16..20 {
                    fake_gb.pixels[y * 40 + b] = if (t / 40000) & 1 != 0 { 255 } else { 0 }
                }
            }
        }
        publish((&raw const fake_gb.pixels).cast());
        if t >= 5_000_000 { 2 } else { 0 }
    }
}
extern "C" fn full(_: *const u8) {
    // SAFETY: The full-refresh callback runs inline on the simulated panel thread.
    unsafe {
        if host_panel.fulls == 1 {
            ORIGIN = host_clock_us
        }
    }
}
extern "C" fn no_memory(size: usize, _: u32) -> bool {
    size > 130000
}

fn play(global: DisplayConfig, game: GameVideo, fail: bool) -> (u32, u32, Option<Recovery>) {
    // SAFETY: No display worker runs concurrently while this test resets and services the panel.
    unsafe {
        assert!(screen_close());
        host_fakes_reset();
        host_panel_reset();
        fake_gb_reset();
        host_panel.scan_us = 14000;
        host_panel.resume_us = 120000;
        host_panel.full_us = 10000;
        host_panel.on_full = Some(full);
        fake_input_boot_event = Some(boot);
        assert_eq!(display_preset_load_active(), 0);
        display_config_set(&global);
        display_config_set_game_video(&game);
        setup(0);
        RELOADS = 0;
        ORIGIN = 0;
        host_heap_fail_hook = if fail { Some(no_memory) } else { None };
        assert_eq!(game_session_play(), 1);
        assert!(!screen_failed());
        host_heap_fail_hook = None;
        assert_eq!(display_config_get().mode, global.mode);
        assert_eq!(display_config_get().graphics, global.graphics);
        assert!(host_panel.fulls == 1);
        home(false);
        let changes = game.overrides & 1 != 0 && game.mode != global.mode;
        assert!(host_panel.fulls == 1 + u32::from(changes));
        while screen_pending() != 0 {
            assert!(screen_service() >= 0)
        }
        (LAUNCHES, RELOADS, TUNING)
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let balanced = DisplayConfig {
        mode: 1,
        dither_black_pulses: 8,
        dither_white_pulses: 8,
        graphics: 1,
        // SAFETY: DisplayConfig and its nested recovery settings contain only integers and booleans.
        ..unsafe { std::mem::zeroed() }
    };
    let base = GameVideo::default();
    let (gradual, reloads, used) = play(balanced, base, false);
    assert!(gradual >= 8 && reloads == 1 && used == Some(unsafe { *display_config_profile(1) }));
    let (count, _, used) = play(
        balanced,
        GameVideo {
            overrides: 4 | 8,
            graphics: 0,
            scene_refresh: true,
            ..base
        },
        false,
    );
    assert!(count > 0 && count < gradual && used == Some(unsafe { *display_config_profile(0) }));
    let (count, reloads, used) = play(
        balanced,
        GameVideo {
            overrides: 4,
            graphics: 2,
            ..base
        },
        false,
    );
    assert!(count == 0 && used.is_none() && reloads == 0);
    let (count, _, used) = play(
        balanced,
        GameVideo {
            overrides: 1,
            mode: 0,
            ..base
        },
        false,
    );
    assert!(count == 0 && used.is_none());
    mode_override(balanced, base);
    let (count, reloads, _) = play(balanced, base, true);
    assert!(count == 0 && reloads == 0);
    assert!(unsafe { screen_close() });
    0
}
fn mode_override(balanced: DisplayConfig, base: GameVideo) {
    let dither = DisplayConfig {
        mode: 0,
        ..balanced
    };
    assert_eq!(play(dither, base, false).0, 0);
    assert!(
        play(
            dither,
            GameVideo {
                overrides: 1,
                mode: 1,
                ..base
            },
            false
        )
        .0 >= 8
    );
}
