//! All three files are mandatory. A new command sequence, raw SPI transport
//! or change in how SDK layouts are obtained requires an independent audit.
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};
const REVIEWED: [(&str, &str); 3] = [
    (
        "gdem_layout.rs",
        "1a1639a0c0ea936939eb9e47d5f7bc617354c5cf9442b4a838bc27184999f6cf",
    ),
    (
        "gdem_panel.rs",
        "32cc1a3501dc309911df38f35d8f4789bd7385834efc8d8998baddc4d5570f85",
    ),
    (
        "gdem_spi.rs",
        "21945319d823b0c17e5031bcc9ad01b3908360ed0e081b5249f94da0a8436155",
    ),
];
pub(super) fn check(root: &Path) -> Result<()> {
    for (name, digest) in REVIEWED {
        let source = fs::read(root.join("main").join(name))?;
        ensure!(
            format!("{:x}", Sha256::digest(source)) == digest,
            "GDEM transport changed: review required ({name})"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_or_modified_transport_requires_review() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("main")).unwrap();
        for (name, _) in REVIEWED {
            let rel = Path::new("main").join(name);
            fs::copy(crate::root().join(&rel), dir.path().join(&rel)).unwrap();
        }
        for (name, _) in REVIEWED {
            let path = dir.path().join("main").join(name);
            let original = fs::read(&path).unwrap();
            fs::remove_file(&path).unwrap();
            assert!(check(dir.path()).is_err());
            fs::write(&path, b"changed").unwrap();
            assert!(check(dir.path()).is_err());
            fs::write(&path, original).unwrap();
            check(dir.path()).unwrap();
        }
    }
}
