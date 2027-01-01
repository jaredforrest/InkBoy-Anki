use std::{ffi::CString, os::unix::ffi::OsStrExt};

use inkboy_core::{
    card_layout::{RenderOutputs, RenderRequest, render_card_shaded},
    font::{BODY_BYTES, orient_body},
};
use std::process::Command;
fn build(dir: &std::path::Path, database: &std::path::Path, gray: bool) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_inkboy-tools"));
    cmd.arg("build-fonts")
        .arg(dir)
        .arg("--font")
        .arg(std::env::var_os("INKBOY_TEST_FONT").unwrap())
        .arg("--collection")
        .arg(database);
    if gray {
        cmd.arg("--four-shade");
    }
    assert!(cmd.status().unwrap().success());
}

fn check_orientation(mut body: [u8; BODY_BYTES], gray: bool) {
    let upright = body;
    assert_eq!(orient_body(&mut body, true), gray);
    if gray {
        for i in 0..200 * 176 {
            let j = 200 * 176 - 1 - i;
            assert_eq!(
                (body[i / 4] >> (2 * (i % 4))) & 3,
                (upright[j / 4] >> (2 * (j % 4))) & 3
            );
        }
    }
}

#[test]
#[ignore = "set INKBOY_TEST_FONT to a scalable font with Latin glyphs"]
fn four_shade_atlas_matches_binary_layout_and_threshold() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("notes.sqlite");
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch("create table notes(flds text); insert into notes values('Hello');")
        .unwrap();
    let root = CString::new(dir.path().as_os_str().as_bytes()).unwrap();
    let mut mono = [0u8; 5000];
    let mut body = [0u8; BODY_BYTES];
    let mut baseline: Vec<[u8; 5000]> = Vec::new();
    for gray in [false, true] {
        build(dir.path(), &database, gray);
        for answer in [false, true] {
            let mut pages = 0;
            body.fill(0xff);
            // SAFETY: root and both C literals outlive the call. Pages, mono and body are distinct locals.
            assert!(unsafe {
                render_card_shaded(
                    RenderRequest {
                        directory: root.as_ptr(),
                        fields: c"Hello\x1fExample".as_ptr(),
                        explicit:
                            c"inkboy:v2:front=hero(0,TEST,TRANSLATE);back=hero(1,ENGLISH,TEST)"
                                .as_ptr(),
                        answer,
                        page: 0,
                    },
                    RenderOutputs {
                        pages: &mut pages,
                        audio: std::ptr::null_mut(),
                        audio_source: std::ptr::null_mut(),
                    },
                    &mut mono,
                    Some(&mut body),
                )
            });
            assert_eq!(pages, 1);
            assert!(mono[4400..].iter().all(|&b| b == 255));
            let mut seen = 0u8;
            for n in 0..200 * 176 {
                let ink = (body[n / 4] >> (2 * (n % 4))) & 3;
                seen |= 1 << ink;
                assert_eq!(ink >= 2, mono[n / 8] & (128 >> (n % 8)) == 0);
            }
            assert_eq!(seen, if gray { 15 } else { 9 });
            if gray {
                assert_eq!(&mono[..], &baseline[answer as usize][..]);
            } else {
                baseline.push(mono);
            }
            check_orientation(body, gray);
        }
    }
}
