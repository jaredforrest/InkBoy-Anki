//! All three files are mandatory. A new command sequence, raw SPI transport
//! or change in how SDK layouts are obtained requires an independent audit.
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};
const REVIEWED: [(&str, &str); 3] = [
    (
        "gdem_layout.rs",
        "881979aae61fbf7ed7980d13ae03c394133bc6bd83f0a13b412a3fa77d2bdbc8",
    ),
    (
        "gdem_panel.rs",
        "a32d68c8637dc14a062d62ecbb2945c942422f14eeb874527c30ea736ec006ac",
    ),
    (
        "gdem_spi.rs",
        "960386cf3e8edf60682a9631337002811f4f6c99bb33a27adbea215bf52cde02",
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
