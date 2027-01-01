//! Compare frame rows and retarget only changed pixels.
use super::{BYTES, Plan, View, classic, policy::Policy, remaining, target};
use core::slice;

struct Frame<'a> {
    binary: &'a [u8],
    game: Option<&'a [u8]>,
    view: View,
    old: View,
    same: bool,
}

fn contains_row(view: View, y: usize) -> bool {
    let top = view.y as usize;
    (top..top + view.height as usize).contains(&y)
}

fn contains_column(view: View, x: usize) -> bool {
    let left = view.x as usize;
    (left..left + view.width as usize).contains(&x)
}

impl Frame<'_> {
    fn game_row(&self, y: usize) -> Option<(usize, &[u8])> {
        let game = self.game?;
        if !contains_row(self.view, y) {
            return None;
        }
        let row = self.view.width as usize / 4;
        let start = (y - self.view.y as usize) * row;
        Some((start, &game[start..start + row]))
    }

    fn game_changed(&self, p: &Plan, game: Option<(usize, &[u8])>, in_old: bool) -> bool {
        match game {
            Some((start, row)) => !self.same || &p.previous_game[start..start + row.len()] != row,
            None => in_old,
        }
    }

    // SAFETY: p must have valid optional history and exclusive access to it.
    unsafe fn apply_row(&self, p: &mut Plan, y: usize, policy: &mut Policy, pending: &mut u32) {
        let game = self.game_row(y);
        let in_old = p.had_game && contains_row(self.old, y);
        let line = y * 25;
        let binary = &self.binary[line..line + 25];
        let game_changed = self.game_changed(p, game, in_old);
        if !game_changed && &p.previous_binary[line..line + 25] == binary {
            return;
        }
        for group in 0..50 {
            let x = group * 4;
            let byte = line + group / 2;
            let (incoming, is_game) = if let Some((start, row)) = game
                && contains_column(self.view, x)
            {
                let j = (x - self.view.x as usize) / 4;
                if self.same && row[j] == p.previous_game[start + j] {
                    continue;
                }
                (row[j], true)
            } else {
                let shift = if group & 1 != 0 { 0 } else { 4 };
                let incoming = (self.binary[byte] >> shift) & 15;
                let old_game = in_old && contains_column(self.old, x);
                if !old_game && incoming == (p.previous_binary[byte] >> shift) & 15 {
                    continue;
                }
                (incoming, false)
            };
            for k in 0..4 {
                let next = shade(incoming, is_game, k);
                // SAFETY: all four pixels are inside this row of the 200x200 frame.
                unsafe { update_pixel(p, y * 200 + x + k, next, policy, pending) };
            }
        }
        p.previous_binary[line..line + 25].copy_from_slice(binary);
        if let Some((start, row)) = game {
            p.previous_game[start..start + row.len()].copy_from_slice(row);
        }
    }
}

fn shade(incoming: u8, is_game: bool, k: usize) -> u8 {
    if is_game {
        3 - ((incoming >> (2 * k)) & 3)
    } else if incoming & (8 >> k) != 0 {
        3
    } else {
        0
    }
}

unsafe fn update_pixel(p: &mut Plan, i: usize, next: u8, policy: &mut Policy, pending: &mut u32) {
    let bit = 128 >> (i % 8);
    let pixel = p.pixel[i];
    if usize::from(next) == target(pixel) {
        return;
    }
    let was_pending = remaining(pixel) != 0;
    let history = if p.history.is_null() {
        None
    } else {
        // SAFETY: i indexes the caller-provided per-pixel history.
        Some(unsafe { &mut *p.history.add(i) })
    };
    let (value, weak) = policy.retarget(pixel, history, usize::from(next));
    p.pixel[i] = value;
    if weak {
        p.weak_wl[i / 8] |= bit;
    } else {
        p.weak_wl[i / 8] &= !bit;
    }
    if remaining(value) != 0 {
        p.active[i / 8] |= bit;
        if !was_pending {
            *pending += 1;
        }
    } else {
        p.active[i / 8] &= !bit;
        if was_pending {
            *pending -= 1;
        }
    }
}

/// # Safety
/// p is an initialized, uniquely borrowed plan with valid geometry and optional history; binary is a
/// readable 5000-byte frame; game is null or a distinct packed frame matching the view.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gray_plan_target(p: *mut Plan, binary: *const u8, game: *const u8) {
    // SAFETY: the caller provides exclusive plan access and a distinct readable frame.
    let p = unsafe { &mut *p };
    // SAFETY: the binary input spans BYTES bytes independently of plan and history.
    let binary = unsafe { slice::from_raw_parts(binary, BYTES) };
    let mut policy = Policy::new(p);
    let mut pending = p.pending;
    let view = classic(p.view);
    let old = classic(p.had_view);
    let game = if game.is_null() {
        None
    } else {
        let len = view.width as usize / 4 * view.height as usize;
        // SAFETY: the caller supplies the packed frame for this view.
        Some(unsafe { slice::from_raw_parts(game, len) })
    };
    let same = game.is_some() && p.had_game && view == old;
    let frame = Frame {
        binary,
        game,
        view,
        old,
        same,
    };
    for y in 0..200 {
        // SAFETY: this entry point owns the plan and its optional history.
        unsafe { frame.apply_row(p, y, &mut policy, &mut pending) };
    }
    p.had_game = game.is_some();
    if p.had_game {
        p.had_view = view;
    }
    p.pending = pending;
    p.history_returns = policy.returns;
    p.history_reversals = policy.reversals;
}
