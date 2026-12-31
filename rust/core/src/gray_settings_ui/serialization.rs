use super::{Adaptive, GrayConfig, Profile};

pub(super) fn to_bytes(profile: Profile) -> [u8; 38] {
    let mut bytes = [0; 38];
    bytes[0] = profile.version;
    bytes[1] = profile.tuning.version;
    for (i, row) in profile.tuning.dose.iter().enumerate() {
        bytes[2 + i * 4..6 + i * 4].copy_from_slice(row);
    }
    bytes[18] = profile.tuning.retarget_gain;
    bytes[19] = profile.tuning.scan_policy;
    bytes[20] = profile.strength;
    bytes[21] = profile.immediate;
    bytes[22] = profile.holds_lo;
    bytes[23] = profile.holds_hi;
    bytes[24] = profile.adaptive.history_mode;
    bytes[25] = profile.adaptive.weak_wl;
    for (i, &delta) in profile.adaptive.return_delta.iter().enumerate() {
        bytes[26 + i] = delta as u8;
    }
    bytes[32..38].copy_from_slice(&profile.adaptive.reverse_percent);
    bytes
}

pub(super) fn from_bytes(bytes: [u8; 38]) -> Profile {
    let mut dose = [[0; 4]; 4];
    for (i, row) in dose.iter_mut().enumerate() {
        row.copy_from_slice(&bytes[2 + i * 4..6 + i * 4]);
    }
    let mut return_delta = [0; 6];
    for (delta, &value) in return_delta.iter_mut().zip(&bytes[26..32]) {
        *delta = value as i8;
    }
    let mut reverse_percent = [0; 6];
    reverse_percent.copy_from_slice(&bytes[32..38]);
    Profile {
        version: bytes[0],
        tuning: GrayConfig {
            version: bytes[1],
            dose,
            retarget_gain: bytes[18],
            scan_policy: bytes[19],
        },
        strength: bytes[20],
        immediate: bytes[21],
        holds_lo: bytes[22],
        holds_hi: bytes[23],
        adaptive: Adaptive {
            history_mode: bytes[24],
            weak_wl: bytes[25],
            return_delta,
            reverse_percent,
        },
    }
}
#[cfg(test)]
mod tests {
    use super::super::{DEFAULT_ADAPTIVE, DEFAULT_CONFIG};
    use super::*;
    #[test]
    fn profile_serialization_preserves_signed_deltas_and_legacy_bytes() {
        let mut profile = Profile {
            version: 3,
            tuning: DEFAULT_CONFIG,
            strength: 3,
            immediate: 0,
            holds_lo: 0x21,
            holds_hi: 0x84,
            adaptive: DEFAULT_ADAPTIVE,
        };
        profile.adaptive.return_delta = [-3, -2, -1, 0, 1, 3];
        let bytes = to_bytes(profile);
        assert_eq!(&bytes[26..32], &[253, 254, 255, 0, 1, 3]);
        assert_eq!(&bytes[22..24], &[0x21, 0x84]);
        assert_eq!(to_bytes(from_bytes(bytes)), bytes);
    }
}
