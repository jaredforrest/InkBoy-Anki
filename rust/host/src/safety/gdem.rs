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
        "d43e75809dd2515ab962a0dd40b5388f7c3e956282b3bc2a8ef9b42918dd7676",
    ),
    (
        "gdem_spi.rs",
        "df0ad4e59a918b810f57db66686aadfd8e4744921043d85d09f759003fe7dd1b",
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
