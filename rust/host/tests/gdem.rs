//! Audit first-light commands, timing, faults and power cutoff on a fake SPI bus.
use inkboy_tools::{root, run};
use sha2::{Digest, Sha256};
use std::process::Command;

#[test]
fn first_light_trace() {
    let work = tempfile::tempdir().unwrap();
    let binary = work.path().join("gdem-trace");
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    run(Command::new(rustc)
        .current_dir(root())
        .args([
            "--edition=2024",
            "-Dwarnings",
            "rust/host/tests/fixtures/gdem_trace.rs",
            "-o",
        ])
        .arg(&binary))
    .unwrap();
    let trace = Command::new(binary).output().unwrap();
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
