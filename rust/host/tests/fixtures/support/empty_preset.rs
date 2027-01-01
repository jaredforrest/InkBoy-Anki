use inkboy_core::display_preset::Preset;

pub(super) const EMPTY: Preset = Preset {
    mode: 0,
    name: [0; 21],
    black_pulses: 0,
    white_pulses: 0,
    gray: [0; 38],
};
