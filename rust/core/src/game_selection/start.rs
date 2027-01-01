use super::{
    c_char, game_session_load_checkpoint, menu_choose, ptr, save_ui_open_load, video_ui_open_game,
};

#[derive(Clone, Copy)]
enum Row {
    Back,
    Continue,
    StartNew,
    LoadState,
    Video,
}

struct SavedGame {
    error: bool,
    resumable: bool,
    slots_present: bool,
}

fn start_rows(saved: SavedGame) -> ([Row; 5], usize) {
    let SavedGame {
        error,
        resumable,
        slots_present,
    } = saved;
    let mut rows = [Row::Back; 5];
    let mut count = 0;
    let mut push = |row| {
        rows[count] = row;
        count += 1;
    };
    if error {
        push(Row::Back);
    } else if resumable {
        push(Row::Continue);
    }
    if slots_present && !resumable {
        push(Row::LoadState);
    }
    push(Row::StartNew);
    if slots_present && resumable {
        push(Row::LoadState);
    }
    push(Row::Video);
    if !error {
        push(Row::Back);
    }
    (rows, count)
}

/// # Safety
/// Name must be a valid C string for the duration of the menu.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_choose_game_start(
    name: *const c_char,
    error: bool,
    resumable: bool,
    slots_present: bool,
) -> bool {
    if !error && !resumable && !slots_present {
        return true;
    }
    let (rows, count) = start_rows(SavedGame {
        error,
        resumable,
        slots_present,
    });
    let items = rows.map(Row::label);
    let mut selected = 0;
    loop {
        // SAFETY: Static row labels and the borrowed game name stay live through this bounded menu.
        let choice = unsafe {
            menu_choose(
                if error {
                    c"SAVE UNAVAILABLE".as_ptr()
                } else {
                    c"SAVED GAME".as_ptr()
                },
                if error {
                    c"OLD FILE KEPT UNTIL YOU PLAY".as_ptr()
                } else {
                    name
                },
                items.as_ptr(),
                count as u32,
                &mut selected,
                ptr::null_mut(),
            )
        };
        if choice < 0 || choice as usize >= count {
            return false;
        }
        match rows[choice as usize] {
            Row::Back => return false,
            Row::StartNew => return true,
            Row::Continue => {
                if game_session_load_checkpoint() {
                    return true;
                }
            }
            Row::LoadState => {
                if save_ui_open_load() {
                    return true;
                }
            }
            // SAFETY: The game picker owns the foreground UI until the video submenu returns.
            Row::Video => unsafe { video_ui_open_game() },
        }
    }
}

impl Row {
    fn label(self) -> *const c_char {
        match self {
            Row::Back => c"\x1bBACK".as_ptr(),
            Row::Continue => c"CONTINUE SAVED".as_ptr(),
            Row::StartNew => c"START NEW".as_ptr(),
            Row::LoadState => c"LOAD STATE".as_ptr(),
            Row::Video => c"VIDEO SETTINGS".as_ptr(),
        }
    }
}
