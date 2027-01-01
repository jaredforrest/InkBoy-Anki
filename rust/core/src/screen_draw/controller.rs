use super::{Frame, black, frame, text_at};

fn shape(x: i32, y: i32) -> bool {
    if !(1..=11).contains(&y) || !(0..=17).contains(&x) {
        return false;
    }
    match y {
        1 => (4..=13).contains(&x),
        2 => (2..=15).contains(&x),
        3..=8 => (1..=16).contains(&x),
        9 => true,
        10 => x <= 4 || x >= 13,
        _ => (1..=3).contains(&x) || (14..=16).contains(&x),
    }
}

fn draw_monitor(frame: &mut Frame, left: usize, offset: usize) {
    for y in 0..10 {
        for x in 0..16 {
            if x == 0 || x == 15 || y == 0 || y == 9 {
                black(frame, left + x, offset + 10 + y);
            }
        }
    }
    for x in 0..18 {
        black(frame, left + x, offset + 21);
    }
}

fn is_control(x: usize, y: usize) -> bool {
    (x == 5 && (4..=7).contains(&y))
        || (y == 5 && (3..=7).contains(&x))
        || (x == 12 && y == 5)
        || (x == 14 && y == 7)
}

fn draw_controller(frame: &mut Frame, left: usize, offset: usize, connected: bool) {
    for y in 0..12 {
        for x in 0..18 {
            let body = shape(x as i32, y as i32);
            let outline = body
                && (!shape(x as i32 - 1, y as i32)
                    || !shape(x as i32 + 1, y as i32)
                    || !shape(x as i32, y as i32 - 1)
                    || !shape(x as i32, y as i32 + 1));
            let controls = is_control(x, y);
            if body
                && (if connected {
                    !controls
                } else {
                    outline || controls
                })
            {
                black(frame, left + x, offset + 10 + y);
            }
        }
    }
    if !connected {
        for i in 0..16 {
            black(frame, left + 1 + i, offset + 9 + i * 12 / 16);
        }
    }
}

/// # Safety
/// Frame is readable and writable for 5000 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screen_draw_controller_status(output: *mut Frame, status: u32) {
    // SAFETY: The caller retains an initialized exclusive panel frame for the controller overlay.
    let frame = unsafe { frame(output) };
    let labels: [&[u8]; 8] = [
        b"BLE OFF",
        b"BLE WAIT",
        b"BLE",
        b"USB OFF",
        b"USB WAIT",
        b"USB",
        b"USB: PC",
        b"WIRED",
    ];
    let Some(label) = labels.get(status as usize) else {
        return;
    };
    let offset = if cfg!(feature = "gdem") { 16 } else { 0 };
    let connected = matches!(status, 2 | 5 | 7);
    let left = (200 - (20 + label.len() * 6)) / 2;
    if status == 6 {
        draw_monitor(frame, left, offset);
    } else {
        draw_controller(frame, left, offset, connected);
    }
    text_at(frame, left + 23, offset + 13, label, 1);
}
