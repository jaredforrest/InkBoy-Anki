use super::{
    CLASSIC, Job, Policy, ResultRow, View,
    budget::{PixelGroup, retarget_group},
    ptr, slice,
};
use core::ops::Range;

fn classic(view: View) -> View {
    if view.width == 0 { CLASSIC } else { view }
}
fn group_ceil(x: usize) -> usize {
    x.div_ceil(4).min(50)
}
fn binary_targets(n: u8) -> u8 {
    ((n >> 3 & 1) | ((n >> 2 & 1) << 2) | ((n >> 1 & 1) << 4) | ((n & 1) << 6)) * 3
}

fn groups(view: View, enabled: bool, y: usize) -> Option<Range<usize>> {
    let top = view.y as usize;
    if !enabled || y < top || y >= top + view.height as usize {
        return None;
    }
    let left = view.x as usize;
    Some(group_ceil(left)..group_ceil(left + view.width as usize))
}

struct Row<'a> {
    binary: &'a [u8],
    prev: &'a [u8],
    game: Range<usize>,
    old: Range<usize>,
    same: bool,
    game_offset: usize,
    incoming: *const u8,
    previous: *const u8,
}

impl Row<'_> {
    #[inline]
    unsafe fn targets(&self, group: usize) -> Option<u8> {
        if self.game.contains(&group) {
            let offset = self.game_offset + (group - self.game.start);
            // SAFETY: Membership in the active game range selects a byte inside the live packed game row.
            let incoming = unsafe { *self.incoming.add(offset) };
            // SAFETY: Matching geometry guarantees the previous frame covers the identical offset.
            if self.same && incoming == unsafe { *self.previous.add(offset) } {
                return None;
            }
            return Some(!incoming);
        }
        let shift = if group & 1 != 0 { 0 } else { 4 };
        let incoming = (self.binary[group / 2] >> shift) & 15;
        if !self.old.contains(&group) && incoming == (self.prev[group / 2] >> shift) & 15 {
            return None;
        }
        Some(binary_targets(incoming))
    }
}

unsafe fn apply_row(policy: &Policy, job: &Job, y: usize, data: Row<'_>, result: &mut ResultRow) {
    let p = job.plan;
    // Both workers may run concurrently. Avoid references to the whole plan
    // and derive disjoint mutable pointers for the rows each worker owns.
    // SAFETY: The caller reserves this row of each plane and holds history configuration fixed.
    let (history, pixels, active, weak, history_mode) = unsafe {
        (
            (*p).history,
            ptr::addr_of_mut!((*p).pixel).cast::<u16>(),
            ptr::addr_of_mut!((*p).active).cast::<u8>(),
            ptr::addr_of_mut!((*p).weak_wl).cast::<u8>(),
            (*p).history_mode,
        )
    };
    for group in 0..50 {
        // SAFETY: These fifty groups cover one 200-pixel row with optional game ranges clipped to the view.
        let Some(targets) = (unsafe { data.targets(group) }) else {
            continue;
        };
        let i = y * 200 + group * 4;
        let byte = y * 25 + group / 2;
        // SAFETY: Four pixels per group and two groups per mask byte keep all writes inside the owned row.
        unsafe {
            retarget_group(
                policy,
                result,
                history_mode,
                targets,
                PixelGroup {
                    pixel: pixels.add(i),
                    history: if history.is_null() {
                        ptr::null_mut()
                    } else {
                        history.add(i)
                    },
                    first_bit: group % 2 * 4,
                    active: active.add(byte),
                    weak: weak.add(byte),
                },
            );
        }
    }
}

pub(super) unsafe fn target_range(
    policy: &Policy,
    job: &Job,
    begin: usize,
    end: usize,
    result: &mut ResultRow,
) {
    // SAFETY: The job pins the frame caches and geometry for the entire dispatch.
    let (prev_binary, prev_game, view, old, had_game) = unsafe { frame_state(job) };
    let row = view.width as usize / 4;
    let vy = view.y as usize;
    let same = !job.game.is_null() && had_game && view == old;
    for y in begin..end {
        let game = groups(view, !job.game.is_null(), y);
        let previous = groups(old, had_game, y);
        let in_new = game.is_some();
        let in_old = previous.is_some();
        // SAFETY: The input holds 25 bytes for each assigned row, separate from the writable cache.
        let binary = unsafe { slice::from_raw_parts(job.binary.add(y * 25), 25) };
        // SAFETY: The worker exclusively owns this 25-byte previous-frame row.
        let prev = unsafe { slice::from_raw_parts_mut(prev_binary.add(y * 25), 25) };
        let changed = binary != prev
            || ((in_new || in_old)
                && (!same
                    // SAFETY: Matching active views place y inside both packed frames with equal row lengths.
                    || unsafe {
                        slice::from_raw_parts(prev_game.add((y - vy) * row), row)
                            != slice::from_raw_parts(job.game.add((y - vy) * row), row)
                    }));
        if !changed {
            continue;
        }
        let data = Row {
            binary,
            prev,
            game: game.unwrap_or(50..50),
            old: previous.unwrap_or(0..0),
            same,
            game_offset: if in_new { (y - vy) * row } else { 0 },
            incoming: job.game,
            previous: prev_game,
        };
        // SAFETY: The scheduler reserves row y across all planes and the source buffers outlive this update.
        unsafe { apply_row(policy, job, y, data, result) };
        prev.copy_from_slice(binary);
        if in_new {
            // SAFETY: An active game row has row bytes of readable input disjoint from the owned cache row.
            unsafe {
                ptr::copy_nonoverlapping(
                    job.game.add((y - vy) * row),
                    prev_game.add((y - vy) * row),
                    row,
                );
            }
        }
    }
}

unsafe fn frame_state(job: &Job) -> (*mut u8, *mut u8, View, View, bool) {
    let p = job.plan;
    // SAFETY: The plan retains both frame caches. Geometry remains fixed until the scheduler joins.
    unsafe {
        (
            ptr::addr_of_mut!((*p).previous_binary).cast::<u8>(),
            ptr::addr_of_mut!((*p).previous_game).cast::<u8>(),
            classic((*p).view),
            classic((*p).had_view),
            (*p).had_game,
        )
    }
}
