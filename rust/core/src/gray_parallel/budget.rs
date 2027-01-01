use super::{History, Policy, ResultRow, gray_routes, route};

#[inline]
fn previous_steps(policy: &Policy, old: usize, h: &History) -> u8 {
    let gray = policy.adaptive_configured && gray_routes(&policy.adaptive);
    if old == 0 {
        h.black_steps
    } else if old == 3 {
        h.white_steps
    } else if gray && h.origin < 4 {
        if old < usize::from(h.origin) {
            h.black_steps
        } else {
            h.white_steps
        }
    } else {
        0
    }
}

#[inline(never)]
fn route_budget(
    policy: &Policy,
    result: &mut ResultRow,
    history_mode: u32,
    packed: u16,
    h: &History,
) -> usize {
    // This route is entered only when returning to the pixel's origin.
    let target = usize::from(h.origin);
    let level = usize::from(packed & 255);
    let remaining = packed & 0xf00 != 0;
    let old = usize::from((packed >> 12) & 3);
    let base = usize::from(policy.budget[0][level][target]);
    let mut budget = usize::from(policy.budget[usize::from(remaining)][level][target]);
    let steps = previous_steps(policy, old, h);
    if let Some(route) = if steps != 0 {
        route(h.origin, old, target)
    } else {
        None
    } && (policy.adaptive_configured || route == 0)
    {
        if !remaining
            && (history_mode & 1) != 0
            && level == old * 64
            && steps == policy.config.dose[h.origin as usize][old]
        {
            let delta = if policy.adaptive_configured {
                policy.adaptive.return_delta[route]
            } else {
                -1
            };
            if delta != 0 {
                budget = (base as i32 + i32::from(delta)).clamp(1, 12) as usize;
                result.returns += 1;
            }
        } else if remaining && base != 0 && (history_mode & 2) != 0 {
            let gain = if policy.adaptive_configured {
                policy.adaptive.reverse_percent[route]
            } else {
                150
            };
            if gain != 0 {
                budget = usize::from(policy.scaled[route + 1][base]);
                result.reversals += 1;
            }
        }
    }
    budget
}

#[inline]
fn set_flag(bits: &mut u8, bit: u8, enabled: bool) {
    if enabled {
        *bits |= bit;
    } else {
        *bits &= !bit;
    }
}

/// Four pixels in a worker-owned row and the matching bit positions in the masks.
pub(super) struct PixelGroup {
    pub(super) pixel: *mut u16,
    pub(super) history: *mut History,
    pub(super) first_bit: usize,
    pub(super) active: *mut u8,
    pub(super) weak: *mut u8,
}

#[inline]
pub(super) unsafe fn retarget_group(
    policy: &Policy,
    result: &mut ResultRow,
    history_mode: u32,
    mut targets: u8,
    group: PixelGroup,
) {
    let PixelGroup { pixel, history, first_bit, active, weak } = group;
    // SAFETY: The row owner supplies distinct live active and weak mask bytes for this four-pixel group.
    let (before_active, before_weak) = unsafe { (*active, *weak) };
    let (mut active_bits, mut weak_bits) = (before_active, before_weak);
    let mut delta = 0;
    for k in 0..4 {
        let target = usize::from(targets & 3);
        targets >>= 2;
        // SAFETY: Each PixelGroup starts at four initialized consecutive pixels and k is below four.
        let packed = unsafe { *pixel.add(k) };
        if target == usize::from((packed >> 12) & 3) {
            continue;
        }
        let level = usize::from(packed & 255);
        let pending = packed & 0xf00 != 0;
        let mut budget = usize::from(policy.budget[usize::from(pending)][level][target]);
        if !history.is_null() {
            // SAFETY: A non-null history plane has one exclusive entry per pixel of this group.
            let h = unsafe { &mut *history.add(k) };
            if usize::from(h.origin) == target && matches!(target, 1 | 2) {
                budget = route_budget(policy, result, history_mode, packed, h);
            }
            let settled = packed & (0xf00 | 63) == 0 && (policy.origin_targets >> target) & 1 != 0;
            *h = History {
                origin: if settled { (level >> 6) as u8 } else { 4 },
                black_steps: 0,
                white_steps: 0,
            };
        }
        // SAFETY: This worker owns the same in-bounds pixel it just read and no borrow of it survives.
        unsafe {
            pixel
                .add(k)
                .write((level | budget << 8 | target << 12 | ((level + 32) >> 6) << 14) as u16);
        }
        let bit = 128u8 >> (first_bit + k);
        let weak_eligible = target == 2 && policy.weak_enabled && (packed & 0x3fff) == 0x30c0;
        set_flag(&mut weak_bits, bit, weak_eligible);
        set_flag(&mut active_bits, bit, budget != 0);
        delta += i32::from(budget != 0) - i32::from(pending);
    }
    // SAFETY: The worker exclusively owns both mask bytes while processing their two nibbles.
    unsafe {
        if weak_bits != before_weak {
            weak.write(weak_bits);
        }
        if active_bits != before_active {
            active.write(active_bits);
        }
    }
    result.pending_delta += delta;
}
