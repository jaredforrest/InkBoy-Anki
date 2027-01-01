#[path = "empty_plan.rs"]
mod empty_plan;
use super::*;
fn target(p: &mut Plan, shade: usize) {
    let game = [(3 - shade) as u8 * 85; 5760];
    // SAFETY: The binary plane and local packed image cover a full target and outlive this call.
    unsafe { gray_plan_target(p, BINARY.as_ptr(), game.as_ptr()) };
}
fn pulse(p: &mut Plan, deliver: bool) {
    let [mut b, mut w] = [[0; 5000]; 2];
    // SAFETY: Two distinct 5000-byte arrays hold masks until optional completion returns.
    unsafe {
        gray_plan_masks(p, b.as_mut_ptr(), w.as_mut_ptr());
        if deliver {
            gray_plan_complete(p, b.as_ptr(), w.as_ptr());
        }
    }
}
fn drain(p: &mut Plan) {
    while p.pending != 0 {
        pulse(p, true);
    }
}
pub(super) fn history() {
    let mut p = empty_plan::new();
    let mut records = vec![History::default(); 40000];
    p.config = TUNING;
    p.history = records.as_mut_ptr();
    p.adaptive_configured = true;
    p.adaptive = QUIET;
    p.history_mode = 3;
    let routes = [(2, 0), (1, 0), (1, 3), (2, 3), (1, 2), (2, 1)];
    for (route, (from, via)) in routes.into_iter().enumerate() {
        // SAFETY: The seed plane and history allocation stay live across this route.
        unsafe { gray_plan_seed(&mut *p, BINARY.as_ptr()) };
        target(&mut p, from);
        drain(&mut p);
        target(&mut p, via);
        drain(&mut p);
        target(&mut p, from);
        assert_eq!(remaining(&p), TUNING.dose[via][from] - u8::from(route == 0));
        assert_eq!(p.history_returns, if route == 0 { 23040 } else { 0 });
        drain(&mut p);
    }
    for (route, (from, via)) in routes.into_iter().enumerate() {
        p.adaptive.return_delta[route] = -1;
        p.adaptive.reverse_percent[route] = 150;
        if route >= 4 {
            p.config.dose[1][2] = 4;
            p.config.dose[2][1] = 4;
        }
        // SAFETY: The seed uses the same full plane after the previous route drained.
        unsafe { gray_plan_seed(&mut *p, BINARY.as_ptr()) };
        target(&mut p, from);
        drain(&mut p);
        target(&mut p, via);
        pulse(&mut p, false);
        target(&mut p, from);
        assert_eq!(p.history_reversals, 0);
        drain(&mut p);
        target(&mut p, via);
        pulse(&mut p, true);
        assert_ne!(remaining(&p), 0);
        let record = records[PROBE];
        assert_eq!(
            if via < from {
                record.black_steps
            } else {
                record.white_steps
            },
            1
        );
        target(&mut p, from);
        assert_eq!((remaining(&p), p.history_reversals), (2, 23040));
        drain(&mut p);
        target(&mut p, via);
        drain(&mut p);
        target(&mut p, from);
        assert_eq!(remaining(&p), p.config.dose[via][from] - 1);
        drain(&mut p);
    }
}
