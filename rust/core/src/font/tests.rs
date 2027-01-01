use super::*;
#[test]
fn batched_rows_preserve_padding_and_short_final_batch() {
    extern crate std;
    use std::{ffi::CString, fs, os::unix::ffi::OsStrExt};

    let dir = std::env::temp_dir().join(std::format!("ibf-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = CString::new(dir.as_os_str().as_bytes()).unwrap();
    // 17 pixels occupy three bytes. Twenty-one rows fit, with one left at EOF.
    let mut file = b"IBF1\x10\0\0\0\x01\0\0\0".to_vec();
    file.extend_from_slice(b"A\0\0\0\0\0\0\0\x11\0\x11\x16\0\0\0\0");
    let mut expected = [255; FRAME_BYTES];
    for row in 0..22 {
        file.extend_from_slice(&[row as u8, 255, 0]);
        expected[25 * row] = row as u8;
        expected[25 * row + 2] = 127;
    }
    fs::write(dir.join("font-16.ibf"), file).unwrap();
    // SAFETY: path is a local CString kept alive for all atlas opens.
    let mut font = unsafe { Font::new(path.as_ptr()) };
    let mut frame = [255; FRAME_BYTES];
    assert!(font.open(16));
    assert!(font.draw(
        &mut Surface {
            mono: &mut frame,
            shades: None
        },
        0,
        0,
        &[65]
    ));
    font.close();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(frame, expected);
}

#[test]
fn ibf2_max_width_clipping_overlap_and_truncation() {
    extern crate std;
    use std::{ffi::CString, fs, os::unix::ffi::OsStrExt};
    let dir = std::env::temp_dir().join(std::format!("ibf2-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = CString::new(dir.as_os_str().as_bytes()).unwrap();
    let mut file = b"IBF2\x10\0\0\0\x01\0\0\0".to_vec();
    file.extend_from_slice(b"A\0\0\0\0\0\0\0\xff\0\xff\x02\0\0\0\0");
    file.extend_from_slice(&[0xe4; 128]);
    let name = dir.join("font-16.ibf");
    fs::write(&name, &file).unwrap();
    // SAFETY: path is a local CString kept alive for all atlas opens.
    let mut font = unsafe { Font::new(path.as_ptr()) };
    assert!(font.open(16));
    let mut binary = [255; FRAME_BYTES];
    let mut gray = [0; BODY_BYTES];
    let mut surface = Surface {
        mono: &mut binary,
        shades: Some(&mut gray),
    };
    // Large origins remain outside the panel even after advances or a glyph row offset.
    assert!(font.draw(&mut surface, i32::MAX, 0, &[65, 65]));
    assert!(font.draw(&mut surface, 0, i32::MAX, &[65]));
    assert!(surface.mono.iter().all(|&byte| byte == 255));
    assert!(
        surface
            .shades
            .as_ref()
            .unwrap()
            .iter()
            .all(|&byte| byte == 0)
    );
    surface.ink(1, 175, 3);
    assert!(font.draw(&mut surface, 0, 175, &[65]));
    assert_eq!(binary[175 * 25], 0x8c);
    assert_eq!(gray[175 * 50], 0xec);
    assert_eq!(gray[BODY_BYTES - 1], 0xe4);
    assert!(binary[4400..].iter().all(|&b| b == 255));
    font.close();
    file.pop();
    fs::write(name, file).unwrap();
    assert!(!font.open(16));
    fs::remove_dir_all(dir).unwrap();
}
