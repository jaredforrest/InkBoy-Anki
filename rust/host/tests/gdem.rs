//! Audit first-light commands, timing, faults and power cutoff on a fake SPI bus.
use inkboy_tools::{root, run};
use sha2::{Digest, Sha256};
use std::process::Command;

#[test]
fn first_light_trace() {
    let work = tempfile::tempdir().unwrap();
    let binary = work.path().join("gdem-trace");
    let cc = std::env::var_os("CC").unwrap_or_else(|| "cc".into());
    run(Command::new(cc)
        .current_dir(root())
        .args([
            "-Wall",
            "-Wextra",
            "-Werror",
            "-std=c11",
            "-fsanitize=address,undefined",
            "-Imain",
            "-Icomponents/esp32-ws154/tests/host_fakes",
            "-Icomponents/esp32-ws154/components/ws154_pins/include",
            "main/gdem_panel.c",
            "rust/host/tests/fixtures/gdem_trace.c",
            "-o",
        ])
        .arg(&binary))
    .unwrap();
    let trace = Command::new(binary).arg("trace").output().unwrap();
    assert!(
        trace.status.success(),
        "{}",
        String::from_utf8_lossy(&trace.stderr)
    );
    // Captured from the reviewed a80b8b3f driver before separating its reset and refresh logic.
    assert_eq!(
        format!("{:x}", Sha256::digest(trace.stdout)),
        "f664fb2b95647fd610b0917eb240c4c533b9f5a47add2f9a36f590474217730f"
    );
}
