//! Parallel grayscale pixel processing. Each worker owns disjoint rows, while
//! the C FreeRTOS bridge retains task creation, priority and join semantics.
use crate::{
    gray_plan::{
        Adaptive, Config, History, MAX_DOSE, Plan, base_budget, delivered_level, gray_routes,
        route, scaled_budgets,
    },
    viewport::{CLASSIC, View},
};
use core::{ptr, slice};
#[repr(C)]
pub struct Policy {
    config: Config,
    adaptive: Adaptive,
    adaptive_configured: bool,
    weak_enabled: bool,
    origin_targets: u32,
    budget: [[[u8; 4]; 193]; 2],
    scaled: [[u8; MAX_DOSE + 1]; 7],
}
crate::target_abi::layout!(Policy, TARGET_POLICY_T_SIZE, TARGET_POLICY_T_ALIGN,
    config => TARGET_POLICY_T_config,
    adaptive => TARGET_POLICY_T_adaptive,
    adaptive_configured => TARGET_POLICY_T_adaptive_configured,
    weak_enabled => TARGET_POLICY_T_weak_enabled,
    origin_targets => TARGET_POLICY_T_origin_targets,
    budget => TARGET_POLICY_T_budget,
    scaled => TARGET_POLICY_T_scaled,
);
#[repr(C)]
#[derive(Default)]
pub struct ResultRow {
    pending_delta: i32,
    returns: u32,
    reversals: u32,
    active_count: u32,
}
crate::target_abi::layout!(ResultRow, PARALLEL_RESULT_T_SIZE, PARALLEL_RESULT_T_ALIGN,
    pending_delta => PARALLEL_RESULT_T_pending_delta,
    returns => PARALLEL_RESULT_T_returns,
    reversals => PARALLEL_RESULT_T_reversals,
    active_count => PARALLEL_RESULT_T_active_count,
);
#[repr(C)]
pub struct Job {
    plan: *mut Plan,
    binary: *const u8,
    game: *const u8,
    follow_black_in: *const u8,
    follow_white_in: *const u8,
    black_out: *mut u8,
    white_out: *mut u8,
    follow_black_out: *mut u8,
    follow_white_out: *mut u8,
    black_in: *const u8,
    white_in: *const u8,
    hold_mask: u32,
    do_target: bool,
    do_masks: bool,
    do_complete: bool,
}
crate::target_abi::layout!(Job, PARALLEL_JOB_T_SIZE, PARALLEL_JOB_T_ALIGN,
    plan => PARALLEL_JOB_T_plan,
    binary => PARALLEL_JOB_T_binary,
    game => PARALLEL_JOB_T_game,
    follow_black_in => PARALLEL_JOB_T_follow_black_in,
    follow_white_in => PARALLEL_JOB_T_follow_white_in,
    black_out => PARALLEL_JOB_T_black_out,
    white_out => PARALLEL_JOB_T_white_out,
    follow_black_out => PARALLEL_JOB_T_follow_black_out,
    follow_white_out => PARALLEL_JOB_T_follow_white_out,
    black_in => PARALLEL_JOB_T_black_in,
    white_in => PARALLEL_JOB_T_white_in,
    hold_mask => PARALLEL_JOB_T_hold_mask,
    do_target => PARALLEL_JOB_T_do_target,
    do_masks => PARALLEL_JOB_T_do_masks,
    do_complete => PARALLEL_JOB_T_do_complete,
);
/// # Safety
/// policy is writable, plan is initialized with valid tuning and geometry, and no worker is using policy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_gray_parallel_build(policy: *mut Policy, plan: *const Plan) {
    let (config, adaptive, configured) = unsafe {
        (
            (*plan).config,
            (*plan).adaptive,
            (*plan).adaptive_configured,
        )
    };
    let mut value = Policy {
        config,
        adaptive,
        adaptive_configured: configured,
        weak_enabled: configured && adaptive.weak_wl != 0,
        origin_targets: if configured && gray_routes(&adaptive) {
            15
        } else {
            9
        },
        budget: [[[0; 4]; 193]; 2],
        scaled: [[0; MAX_DOSE + 1]; 7],
    };
    value.scaled = scaled_budgets(&config, &adaptive, configured);
    for level in 0..=192 {
        for shade in 0..4 {
            let base = usize::from(base_budget(&config, level, shade));
            value.budget[0][level][shade] = base as u8;
            value.budget[1][level][shade] = if base == 0 { 0 } else { value.scaled[0][base] };
        }
    }
    unsafe {
        policy.write(value);
    }
}
#[inline(never)]
fn route_budget(
    policy: &Policy,
    result: &mut ResultRow,
    history_mode: u32,
    packed: u16,
    h: &History,
    target: usize,
) -> usize {
    let level = usize::from(packed & 255);
    let remaining = packed & 0xf00 != 0;
    let old = usize::from((packed >> 12) & 3);
    let base = usize::from(policy.budget[0][level][target]);
    let mut budget = usize::from(policy.budget[usize::from(remaining)][level][target]);
    let gray = policy.adaptive_configured && gray_routes(&policy.adaptive);
    let steps = if old == 0 {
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
    };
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
unsafe fn retarget_group(
    policy: &Policy,
    result: &mut ResultRow,
    history_mode: u32,
    pixel: *mut u16,
    history: *mut History,
    mut targets: u8,
    first_bit: usize,
    active: *mut u8,
    weak: *mut u8,
) {
    let (before_active, before_weak) = unsafe { (*active, *weak) };
    let (mut active_bits, mut weak_bits) = (before_active, before_weak);
    let mut delta = 0;
    for k in 0..4 {
        let target = usize::from(targets & 3);
        targets >>= 2;
        let packed = unsafe { *pixel.add(k) };
        if target == usize::from((packed >> 12) & 3) {
            continue;
        }
        let level = usize::from(packed & 255);
        let pending = packed & 0xf00 != 0;
        let mut budget = usize::from(policy.budget[usize::from(pending)][level][target]);
        if !history.is_null() {
            let h = unsafe { &mut *history.add(k) };
            if usize::from(h.origin) == target && matches!(target, 1 | 2) {
                budget = route_budget(policy, result, history_mode, packed, h, target);
            }
            let settled = packed & (0xf00 | 63) == 0 && (policy.origin_targets >> target) & 1 != 0;
            *h = History {
                origin: if settled { (level >> 6) as u8 } else { 4 },
                black_steps: 0,
                white_steps: 0,
            };
        }
        unsafe {
            pixel
                .add(k)
                .write((level | budget << 8 | target << 12 | ((level + 32) >> 6) << 14) as u16);
        }
        let bit = 128u8 >> (first_bit + k);
        let weak_eligible = target == 2 && policy.weak_enabled && (packed & 0x3fff) == 0x30c0;
        if weak_eligible {
            weak_bits |= bit;
        } else {
            weak_bits &= !bit;
        }
        if budget != 0 {
            active_bits |= bit;
        } else {
            active_bits &= !bit;
        }
        delta += i32::from(budget != 0) - i32::from(pending);
    }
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
fn classic(view: View) -> View {
    if view.width == 0 { CLASSIC } else { view }
}
fn group_ceil(x: usize) -> usize {
    x.div_ceil(4).min(50)
}
fn binary_targets(n: u8) -> u8 {
    ((n >> 3 & 1) | ((n >> 2 & 1) << 2) | ((n >> 1 & 1) << 4) | ((n & 1) << 6)) * 3
}
unsafe fn target_range(
    policy: &Policy,
    job: &Job,
    begin: usize,
    end: usize,
    result: &mut ResultRow,
) {
    let p = job.plan;
    // Both workers may run concurrently. Avoid references to the whole plan
    // and derive disjoint mutable pointers for the rows each worker owns.
    let (history, pixels, active, weak, prev_binary, prev_game, view, old, had_game, history_mode) = unsafe {
        (
            (*p).history,
            ptr::addr_of_mut!((*p).pixel).cast::<u16>(),
            ptr::addr_of_mut!((*p).active).cast::<u8>(),
            ptr::addr_of_mut!((*p).weak_wl).cast::<u8>(),
            ptr::addr_of_mut!((*p).previous_binary).cast::<u8>(),
            ptr::addr_of_mut!((*p).previous_game).cast::<u8>(),
            classic((*p).view),
            classic((*p).had_view),
            (*p).had_game,
            (*p).history_mode,
        )
    };
    let (vx, vy, vw, vh) = (
        view.x as usize,
        view.y as usize,
        view.width as usize,
        view.height as usize,
    );
    let (ox, oy, ow, oh) = (
        old.x as usize,
        old.y as usize,
        old.width as usize,
        old.height as usize,
    );
    let row = vw / 4;
    let same = !job.game.is_null() && had_game && view == old;
    for y in begin..end {
        let in_new = !job.game.is_null() && y >= vy && y < vy + vh;
        let in_old = had_game && y >= oy && y < oy + oh;
        let binary = unsafe { slice::from_raw_parts(job.binary.add(y * 25), 25) };
        let prev = unsafe { slice::from_raw_parts_mut(prev_binary.add(y * 25), 25) };
        let changed = binary != prev
            || ((in_new || in_old)
                && (!same
                    || unsafe {
                        slice::from_raw_parts(prev_game.add((y - vy) * row), row)
                            != slice::from_raw_parts(job.game.add((y - vy) * row), row)
                    }));
        if !changed {
            continue;
        }
        let (game_begin, game_end) = if in_new {
            (group_ceil(vx), group_ceil(vx + vw))
        } else {
            (50, 50)
        };
        let (old_begin, old_end) = if in_old {
            (group_ceil(ox), group_ceil(ox + ow))
        } else {
            (0, 0)
        };
        for group in 0..50 {
            let targets = if group >= game_begin && group < game_end {
                let offset = (y - vy) * row + (group - game_begin);
                let incoming = unsafe { *job.game.add(offset) };
                if same && incoming == unsafe { *prev_game.add(offset) } {
                    continue;
                }
                !incoming
            } else {
                let shift = if group & 1 != 0 { 0 } else { 4 };
                let incoming = (binary[group / 2] >> shift) & 15;
                if (group < old_begin || group >= old_end)
                    && incoming == (prev[group / 2] >> shift) & 15
                {
                    continue;
                }
                binary_targets(incoming)
            };
            let i = y * 200 + group * 4;
            let byte = y * 25 + group / 2;
            unsafe {
                retarget_group(
                    policy,
                    result,
                    history_mode,
                    pixels.add(i),
                    if history.is_null() {
                        ptr::null_mut()
                    } else {
                        history.add(i)
                    },
                    targets,
                    group % 2 * 4,
                    active.add(byte),
                    weak.add(byte),
                );
            }
        }
        prev.copy_from_slice(binary);
        if in_new {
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
unsafe fn row_idle(active: *const u8, row: usize) -> bool {
    let from = unsafe { active.add(row * 25) };
    let mut any = u32::from(unsafe { *from.add(24) });
    for i in 0..6 {
        any |= unsafe { from.cast::<u32>().add(i).read_unaligned() };
    }
    any == 0
}
unsafe fn mask_range(job: &Job, begin: usize, end: usize) -> u32 {
    let active = unsafe { ptr::addr_of!((*job.plan).active).cast::<u8>() };
    let pixels = unsafe { ptr::addr_of!((*job.plan).pixel).cast::<u16>() };
    let length = (end - begin) * 25;
    unsafe {
        ptr::write_bytes(job.black_out.add(begin * 25), 0, length);
        ptr::write_bytes(job.white_out.add(begin * 25), 0, length);
    }
    let follow = !job.follow_black_out.is_null();
    if follow {
        unsafe {
            ptr::write_bytes(job.follow_black_out.add(begin * 25), 0, length);
            ptr::write_bytes(job.follow_white_out.add(begin * 25), 0, length);
        }
    }
    let hold = if follow { job.hold_mask } else { 0xffff };
    let mut count = 0;
    for y in begin..end {
        if unsafe { row_idle(active, y) } {
            continue;
        }
        for byte in y * 25..y * 25 + 25 {
            let mut bits = unsafe { *active.add(byte) };
            let (mut b, mut w, mut fb, mut fw) = (0, 0, 0, 0);
            while bits != 0 {
                let shift = bits.trailing_zeros() as usize;
                let bit = 1u8 << shift;
                let state = unsafe { *pixels.add(byte * 8 + 7 - shift) };
                let lighten = (state >> 6) & 0xc0 > state & 255;
                let next = state & 0xf00 > 0x100 && (hold >> (state >> 12)) & 1 == 0;
                if lighten {
                    w |= bit;
                    if next {
                        fw |= bit;
                    }
                } else {
                    b |= bit;
                    if next {
                        fb |= bit;
                    }
                }
                bits &= bits - 1;
                count += 1;
            }
            unsafe {
                job.black_out.add(byte).write(b);
                job.white_out.add(byte).write(w);
                if follow {
                    job.follow_black_out.add(byte).write(fb);
                    job.follow_white_out.add(byte).write(fw);
                }
            }
        }
    }
    count
}
unsafe fn complete_range(job: &Job, begin: usize, end: usize, result: &mut ResultRow) {
    let p = job.plan;
    let (history, pixels, active, gray) = unsafe {
        (
            (*p).history,
            ptr::addr_of_mut!((*p).pixel).cast::<u16>(),
            ptr::addr_of_mut!((*p).active).cast::<u8>(),
            (*p).adaptive_configured && gray_routes(&(*p).adaptive),
        )
    };
    let counted = if history.is_null() {
        0
    } else if gray {
        15
    } else {
        9
    };
    for y in begin..end {
        if unsafe { row_idle(active, y) } {
            continue;
        }
        for byte in y * 25..y * 25 + 25 {
            let (b, w) = unsafe {
                (
                    u32::from(*job.black_in.add(byte)),
                    u32::from(*job.white_in.add(byte)),
                )
            };
            let fb = if job.follow_black_in.is_null() {
                0
            } else {
                u32::from(unsafe { *job.follow_black_in.add(byte) })
            };
            let fw = if job.follow_white_in.is_null() {
                0
            } else {
                u32::from(unsafe { *job.follow_white_in.add(byte) })
            };
            let before = unsafe { *active.add(byte) };
            let mut remaining_active = before;
            let mut bits = (b | w | fb | fw) & u32::from(before);
            let directions = (w & !b) | ((b & !w) << 8) | ((fw & !fb) << 16) | ((fb & !fw) << 24);
            while bits != 0 {
                let shift = bits.trailing_zeros() as usize;
                let i = byte * 8 + 7 - shift;
                bits &= bits - 1;
                let state = unsafe { *pixels.add(i) };
                let shade = usize::from((state >> 12) & 3);
                let level = usize::from(state & 255);
                let goal = shade * 64;
                let remaining = usize::from((state >> 8) & 15);
                if level == goal {
                    continue;
                }
                let darken = usize::from(level > goal);
                let selected = directions >> (shift + 8 * darken);
                let steps = ((selected & 1) + ((selected >> 16) & 1)) as usize;
                let delivered = steps.min(remaining);
                if delivered == 0 {
                    continue;
                }
                let next = delivered_level(shade, level, remaining, delivered);
                if remaining == delivered {
                    remaining_active &= !(1 << shift);
                    result.pending_delta -= 1;
                }
                unsafe {
                    pixels
                        .add(i)
                        .write((state & 0xf000) | (((remaining - delivered) << 8 | next) as u16));
                }
                if (counted >> shade) & 1 != 0 {
                    let h = unsafe { &mut *history.add(i) };
                    let counter = if darken != 0 {
                        &mut h.black_steps
                    } else {
                        &mut h.white_steps
                    };
                    *counter = counter.saturating_add(delivered as u8);
                }
            }
            if remaining_active != before {
                unsafe {
                    active.add(byte).write(remaining_active);
                }
            }
        }
    }
}
/// # Safety
/// job is initialized with valid plan and buffer pointers; the assigned row range is within 0..200 and disjoint from all concurrent workers. policy is initialized for target operations, and result is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inkboy_gray_parallel_run(
    policy: *const Policy,
    job: *const Job,
    begin: u32,
    end: u32,
    result: *mut ResultRow,
) {
    let job = unsafe { &*job };
    let mut out = ResultRow::default();
    let (begin, end) = (begin as usize, end as usize);
    if job.do_target {
        unsafe {
            target_range(&*policy, job, begin, end, &mut out);
        }
    }
    if job.do_masks {
        out.active_count = unsafe { mask_range(job, begin, end) };
    }
    if job.do_complete {
        unsafe {
            complete_range(job, begin, end, &mut out);
        }
    }
    unsafe {
        result.write(out);
    }
}
