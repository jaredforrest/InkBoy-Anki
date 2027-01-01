#[path = "support/empty_preset.rs"]
mod empty_preset;
use inkboy_core::{display_preset::*, preset_json::*};
use std::{
    ffi::{CStr, c_char},
    ptr::{null, null_mut},
};

const STATUS: [&str; 7] = [
    "OK",
    "TOO_LARGE",
    "MALFORMED",
    "WRONG_FORMAT",
    "WRONG_MODE",
    "MISSING_KEY",
    "BAD_VALUE",
];

// Percent escapes keep the malformed UTF-8, embedded NULs and line endings byte exact.
fn payload(text: &str, len: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(len + 1);
    let mut parts = text.split('%');
    bytes.extend(parts.next().unwrap().as_bytes());
    for part in parts {
        bytes.push(u8::from_str_radix(&part[..2], 16).unwrap());
        bytes.extend(&part.as_bytes()[2..]);
    }
    assert_eq!(bytes.len(), len);
    bytes.push(0);
    bytes
}

fn check_case(line: &str) {
    let columns = line.split('\t').collect::<Vec<_>>();
    let [label, mode, status, text, length] = columns[..] else {
        panic!("bad test row")
    };
    let mode = match mode {
        "DITHERED" => 0,
        "GRAYSCALE" => 1,
        _ => panic!("{label}"),
    };
    let len = length.parse().unwrap();
    let json = payload(text, len);
    let mut out = std::mem::MaybeUninit::<Preset>::uninit();
    // SAFETY: Every output byte is initialized to a sentinel and only successful decoding yields a Preset.
    unsafe {
        out.as_mut_ptr().write_bytes(0xa5, 1);
        let result = preset_json_decode(json.as_ptr().cast(), len, mode, out.as_mut_ptr());
        assert_eq!(STATUS[result as usize], status, "{label}");
        if result == 0 {
            assert!(display_preset_valid(out.as_ptr()));
            assert_eq!(out.assume_init().mode, mode);
        } else {
            // Failure must preserve the entire caller buffer.
            let bytes = std::slice::from_raw_parts(out.as_ptr().cast::<u8>(), size_of::<Preset>());
            assert!(bytes.iter().all(|&v| v == 0xa5), "{label}");
        }
    }
}

fn decode_cases() {
    let cases = [
        include_str!("support/json/format.tsv"),
        include_str!("support/json/dark_sources.tsv"),
        include_str!("support/json/light_sources.tsv"),
        include_str!("support/json/black_routes.tsv"),
        include_str!("support/json/white_routes.tsv"),
        include_str!("support/json/gray_routes.tsv"),
        include_str!("support/json/boundaries.tsv"),
    ];
    assert_eq!(
        cases
            .into_iter()
            .flat_map(str::lines)
            .inspect(|line| check_case(line))
            .count(),
        673
    );
}

fn check_text(p: &Preset, text: &[u8]) -> Preset {
    let mut json = [0; 2048];
    let mut len = 0;
    let mut out = empty_preset::EMPTY;
    // SAFETY: The local JSON buffer covers the declared capacity and success produces terminated names.
    unsafe {
        assert!(preset_json_encode(
            p,
            json.as_mut_ptr(),
            json.len(),
            &mut len
        ));
        assert_eq!(len, text.len());
        assert_eq!(CStr::from_ptr(json.as_ptr().cast()).to_bytes(), text);
        assert_eq!(
            preset_json_decode(json.as_ptr().cast(), len, p.mode, &mut out),
            0
        );
        assert!(display_preset_same_settings(p, &out));
        assert_eq!(
            CStr::from_ptr(p.name.as_ptr()),
            CStr::from_ptr(out.name.as_ptr())
        );
    }
    out
}

fn exact_text() {
    // SAFETY: Mode one selects the static grayscale default, which is copied before editing.
    let mut p = unsafe { *display_preset_default(1) };
    check_text(
        // SAFETY: Mode zero selects the permanent dithered preset.
        unsafe { &*display_preset_default(0) },
        include_bytes!("support/json/dither.json"),
    );
    check_text(&p, include_bytes!("support/json/gray.json"));
    assert_eq!(
        p.gray,
        [
            3, 1, 0, 2, 4, 7, 4, 0, 2, 6, 4, 3, 0, 5, 7, 6, 3, 0, 2, 0, 0, 1, 103, 230, 3, 0, 255,
            0, 0, 0, 0, 0, 150, 0, 0, 0, 0, 0
        ]
    );
    p.gray = [
        3, 1, 0, 1, 12, 3, 5, 0, 6, 7, 8, 9, 0, 10, 11, 2, 4, 0, 4, 1, 2, 0, 109, 165, 2, 2, 253,
        3, 0, 2, 255, 1, 50, 0, 75, 200, 125, 175,
    ];
    p.name[..8].copy_from_slice(&(*b"Alt Two\0").map(|v| v as c_char));
    assert!(unsafe { display_preset_valid(&p) });
    let decoded = check_text(&p, include_bytes!("support/json/alt.json"));
    assert_eq!(decoded.gray, p.gray);
    assert_eq!((decoded.black_pulses, decoded.white_pulses), (0, 0));
}

fn limits() {
    let mut buf = [0; 2048];
    let json = buf.as_mut_ptr();
    let gray = display_preset_default(1);
    let mut len = 0;
    // SAFETY: Capacities stay within buf and invalid null arguments exercise documented rejection paths.
    unsafe {
        assert!(preset_json_encode(gray, json, buf.len(), &mut len));
        assert!(len < buf.len() && len < 8192);
        for size in 1..=len {
            assert!(!preset_json_encode(gray, json, size, null_mut()));
        }
        assert!(preset_json_encode(gray, json, len + 1, null_mut()));
        let mut bad = *gray;
        bad.gray[20] = 4;
        assert!(!preset_json_encode(&bad, json, buf.len(), &mut len));
        bad = *display_preset_default(0);
        bad.white_pulses = 9;
        assert!(!preset_json_encode(&bad, json, buf.len(), &mut len));
        assert!(!preset_json_encode(null(), json, buf.len(), &mut len));
        assert!(!preset_json_encode(gray, null_mut(), 10, &mut len));
        for i in 0..STATUS.len() {
            assert_ne!(
                CStr::from_ptr(preset_json_status_name(i as u32)),
                c"unknown"
            );
        }
        assert_eq!(CStr::from_ptr(preset_json_status_name(99)), c"unknown");
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    assert_eq!(argc, 2);
    // SAFETY: The checked argv slot supplies the terminated decoder case name.
    match unsafe { CStr::from_ptr(*argv.add(1)) }.to_bytes() {
        b"decode" => decode_cases(),
        b"text" => exact_text(),
        b"limits" => limits(),
        _ => panic!(),
    }
    0
}
