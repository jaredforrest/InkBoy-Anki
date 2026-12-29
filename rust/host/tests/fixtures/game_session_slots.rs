#[path = "support/session.rs"]
mod session;
use crate::{
    fake_game_storage::fake_storage as card, fake_gb_emulator::fake_gb as gb,
    fake_menu::fake_menu_hook,
};
use inkboy_core::{
    game_checkpoints::*,
    game_session::{
        fixtures::*, game_session_slot_exists, inkboy_game_mark_dirty as mark,
        inkboy_game_state_dirty as dirty,
    },
};
use std::{
    cell::RefCell,
    ffi::{CStr, c_char},
};
unsafe extern "C" {
    static mut host_mutexes_held: u32;
}
#[derive(Default)]
struct Menu {
    pick: String,
    shown: String,
    title: String,
    count: u32,
}
thread_local! {static MENU:RefCell<Menu>=RefCell::default();}
type Text = *const c_char;
unsafe extern "C" fn choose(
    title: Text,
    _: Text,
    items: *const Text,
    count: u32,
    _: *mut u32,
    _: *mut i32,
) -> i32 {
    MENU.with_borrow_mut(|menu| unsafe {
        menu.count += 1;
        if menu.count > 1 {
            return -1;
        }
        menu.title = CStr::from_ptr(title).to_str().unwrap().into();
        let mut choice = -1;
        for i in 0..count {
            let item = CStr::from_ptr(items.add(i as usize).read())
                .to_str()
                .unwrap();
            menu.shown.push_str(item);
            menu.shown.push('|');
            if item == menu.pick {
                choice = i as i32
            }
        }
        choice
    })
}
fn start(item: &str) -> bool {
    MENU.replace(Menu {
        pick: item.into(),
        ..Menu::default()
    });
    choose_start()
}
fn save_slots() {
    unsafe {
        let mut exists = true;
        assert_eq!(game_session_slot_exists(0, &mut exists), 0x102);
        assert!(game_session_slot_exists(1, &mut exists) == 0 && !exists);
        assert!(!game_session_save_slot(4) && !game_session_load_slot(0));
        gb.live_state[0] = 11;
        mark(true);
        assert!(game_session_save_slot(1) && dirty() && card.state_writes == 0);
        gb.live_state[0] = 22;
        assert!(game_session_save_slot(3));
        assert!(game_session_has_slot(1) && !game_session_has_slot(2) && game_session_has_slot(3));
        card.save_slot_error = -1;
        assert!(!game_session_save_slot(1) && card.slots[0][0] == 11);
        card.save_slot_error = 0;
    }
}
fn load_slots() {
    unsafe {
        gb.live_state[0] = 33;
        assert!(!game_session_load_slot(2) && gb.live_state[0] == 33);
        gb.state_load_fails = true;
        assert!(!game_session_load_slot(1) && gb.live_state[0] == 33);
        gb.state_load_fails = false;
        assert!(game_session_load_slot(1) && gb.live_state[0] == 11 && dirty());
        assert!(pending());
        assert!(game_session_ensure_saved() && card.state_writes != 0 && !pending());
        assert!(card.slots[2][0] == 22 && host_mutexes_held == 0);
    }
}
fn expect_menu(title: &str, shown: &str) {
    assert!(!start(""));
    MENU.with_borrow(|menu| {
        assert_eq!(menu.title, title);
        assert_eq!(menu.shown, shown)
    });
}
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    unsafe { fake_menu_hook = Some(choose) }
    session::start(c"test.gb", 32768);
    save_slots();
    load_slots();
    unsafe {
        card.has_state_error = -1;
        expect_menu(
            "SAVE UNAVAILABLE",
            "BACK|LOAD STATE|START NEW|VIDEO SETTINGS|",
        );
        assert!(start("START NEW") && !start("LOAD STATE") && MENU.with_borrow(|m| m.count > 1));
        card.has_state_error = 0;
        card.has_state = false;
        expect_menu("SAVED GAME", "LOAD STATE|START NEW|VIDEO SETTINGS|BACK|");
        card.has_state = true;
        expect_menu(
            "SAVED GAME",
            "CONTINUE SAVED|START NEW|LOAD STATE|VIDEO SETTINGS|BACK|",
        );
        card.has_slot = [false; 3];
        expect_menu(
            "SAVED GAME",
            "CONTINUE SAVED|START NEW|VIDEO SETTINGS|BACK|",
        );
        card.has_state = false;
        assert!(start("") && MENU.with_borrow(|m| m.count == 0));
    }
    0
}
