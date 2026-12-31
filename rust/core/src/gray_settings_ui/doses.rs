use super::{
    GrayConfig, Label, Write, c_char, choose, gray_profile_current, holds_save, ptr, screen_failed,
    settings_save,
};

fn label_doses(
    labels: &mut [Label; 12],
    items: &mut [*const c_char; 13],
    pairs: [[usize; 2]; 6],
    config: GrayConfig,
    holds: u16,
) {
    let names = ["BLACK", "DARK", "LIGHT", "WHITE"];
    for (i, [from, to]) in pairs.into_iter().enumerate() {
        let _ = write!(
            labels[2 * i],
            "{} > {}: {}",
            names[from],
            names[to],
            config.dose[from][to]
        );
        let _ = write!(
            labels[2 * i + 1],
            "{} > {} HOLD: {}",
            names[from],
            names[to],
            if holds & (1 << (from * 4 + to)) != 0 {
                "ON"
            } else {
                "OFF"
            }
        );
        items[2 * i] = labels[2 * i].ptr();
        items[2 * i + 1] = labels[2 * i + 1].ptr();
    }
    items[12] = c"\x1bBACK".as_ptr();
}

pub(super) fn dose_settings(lighten: bool) {
    let pairs = if lighten {
        [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]]
    } else {
        [[3, 2], [3, 1], [3, 0], [2, 1], [2, 0], [1, 0]]
    };
    let mut selected = 0;
    while !unsafe { screen_failed() } {
        let mut labels: [Label; 12] = core::array::from_fn(|_| Label::new());
        let mut items = [ptr::null(); 13];
        let config = gray_profile_current().tuning;
        let holds = gray_profile_current().holds();
        label_doses(&mut labels, &mut items, pairs, config, holds);
        let mut direction = 1;
        let choice = choose(
            if lighten {
                c"LIGHTEN DOSES"
            } else {
                c"DARKEN DOSES"
            },
            if gray_profile_current().immediate != 0 {
                c"LEFT/RIGHT: DOSE OR HOLD"
            } else {
                c"PAIR MODE OFF - HOLDS INACTIVE"
            },
            &items,
            &mut selected,
            &mut direction,
        );
        if choice < 0 || choice == 12 {
            return;
        }
        let [from, to] = pairs[choice as usize / 2];
        if choice & 1 != 0 {
            holds_save(holds ^ (1 << (from * 4 + to)));
            continue;
        }
        let mut next = config;
        let dose = &mut next.dose[from][to];
        if direction > 0 && *dose < 12 {
            *dose += 1;
        }
        if direction < 0 && *dose > 1 {
            *dose -= 1;
        }
        if next != config {
            settings_save(next);
        }
    }
}
