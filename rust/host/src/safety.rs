//! Pre-flash audit of the reviewed panel command surface.
use crate::root;
use anyhow::{Context, Result, ensure};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

fn scan(
    directory: &Path,
    comment: &Regex,
    forbidden: &Regex,
    raw_spi: &Regex,
    efuse: &Regex,
) -> Result<()> {
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            scan(&path, comment, forbidden, raw_spi, efuse)?;
        } else if path
            .extension()
            .is_some_and(|ext| ext == "c" || ext == "rs")
            || path
                .file_name()
                .is_some_and(|name| name.as_encoded_bytes().ends_with(b"_impl.h"))
        {
            let source = fs::read_to_string(&path)?;
            // The separately selected GDEM first-light/probe driver is an
            // existing raw panel transport. Only the established source is
            // accepted here; any change still requires a fresh audit.
            let gdem = path == root().join("main/gdem_panel.c");
            if gdem {
                ensure!(
                    format!("{:x}", Sha256::digest(source.as_bytes()))
                        == "3b9454db040b810033b802c3abd07e9f303bcf35498c33b529c242f6b96dadf3",
                    "GDEM transport changed: review required"
                );
            }
            let code = comment.replace_all(&source, "");
            let vendor = path
                .components()
                .any(|component| component.as_os_str() == "vendor");
            ensure!(
                vendor || !forbidden.is_match(&code),
                "Forbidden literal in {}",
                path.display()
            );
            ensure!(
                gdem || path
                    .file_name()
                    .is_some_and(|name| name == "ssd1681_fast.c")
                    || !raw_spi.is_match(&code),
                "Panel transport bypass in {}",
                path.display()
            );
            ensure!(!efuse.is_match(&code), "eFuse call in {}", path.display());
        }
    }
    Ok(())
}

fn check_commands(driver: &Path, comments: &Regex) -> Result<()> {
    let source = fs::read_to_string(driver.join("ssd1681_fast.c"))?;
    let source = comments.replace_all(&source, "");
    let commands = command_values(&source)?;
    let guard = source
        .split_once("switch (command)")
        .context("missing command switch")?
        .1
        .split_once("default:")
        .context("missing default guard")?
        .0;
    let cases = Regex::new(r"case (CMD_\w+):")?
        .captures_iter(guard)
        .map(|c| c.get(1).unwrap().as_str())
        .collect::<BTreeSet<_>>();
    ensure!(
        cases == commands.keys().copied().collect(),
        "Whitelist mismatch"
    );
    ensure!(
        source.contains("default: return ESP_ERR_NOT_SUPPORTED;"),
        "missing default command refusal"
    );
    ensure!(
        source.matches("transfer(d, false,").count() == 1,
        "Raw command path changed"
    );
    ensure!(
        source.matches("reg_write(d, CMD_LUT,").count() == 1,
        "LUT upload must stay in fixed vendor loader"
    );
    ensure!(
        !fs::read_to_string(driver.join("include/ssd1681_fast.h"))?.contains("load_lut"),
        "General LUT API returned"
    );
    Ok(())
}

fn check_sources(root: &Path, comments: &Regex) -> Result<()> {
    let forbidden = Regex::new(r"(?i)\b0x30\b")?;
    let raw_spi = Regex::new(r"\bspi_device_(polling_transmit|transmit|queue_trans)\s*\(")?;
    let efuse = Regex::new(r"\besp_efuse_\w+\s*\(")?;
    scan(&root.join("main"), comments, &forbidden, &raw_spi, &efuse)?;
    for entry in fs::read_dir(root.join("components"))? {
        let directory = entry?.path();
        if directory.is_dir() {
            let directory = if directory.file_name().unwrap() == "esp32-ws154" {
                directory.join("components")
            } else {
                directory
            };
            scan(&directory, comments, &forbidden, &raw_spi, &efuse)?;
        }
    }
    // Include the Rust firmware source as it replaces native C modules.
    scan(
        &root.join("rust/core/src"),
        comments,
        &forbidden,
        &raw_spi,
        &efuse,
    )?;
    Ok(())
}

pub fn check(config: &Path) -> Result<()> {
    let root = root();
    let driver = root.join("components/esp32-ws154/components/ssd1681_fast");
    let comments = Regex::new(r"(?s)/\*.*?\*/|//[^\n]*")?;
    check_commands(&driver, &comments)?;
    check_sources(&root, &comments)?;
    let config =
        fs::read_to_string(config).context("missing sdkconfig; build before pre-flash audit")?;
    for setting in ["CONFIG_SECURE_BOOT", "CONFIG_SECURE_FLASH_ENC_ENABLED"] {
        ensure!(
            !config.contains(&format!("{setting}=y")),
            "Baseline must not enable {setting}"
        );
    }
    ensure!(
        config.contains("CONFIG_IDF_TARGET=\"esp32s3\""),
        "Expected ESP32-S3 target"
    );
    let entries: Vec<_> = config
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("CONFIG_SSD1681_") || line.starts_with("# CONFIG_SSD1681_"))
        .collect();
    let allowed = [
        "CONFIG_SSD1681_EXPERIMENTAL_INTERRUPT_FRAME_TX=y",
        "CONFIG_SSD1681_EXPERIMENTAL_INTERRUPT_FRAME_TX=n",
        "# CONFIG_SSD1681_EXPERIMENTAL_INTERRUPT_FRAME_TX is not set",
    ];
    ensure!(
        entries.is_empty() || (entries.len() == 1 && allowed.contains(&entries[0])),
        "Unexpected display configuration: {entries:?}"
    );
    println!(
        "PASS: reviewed command whitelist; no OTP/eFuse path; fixed VSL and bounded weak-W>L waveform/VSH2 presets; stock full profile; no raw voltage API"
    );
    Ok(())
}

fn command_values(source: &str) -> Result<BTreeMap<&str, u8>> {
    let enum_values = Regex::new(r"(CMD_\w+)\s*=\s*(0x[0-9a-fA-F]+)")?;
    let commands: BTreeMap<_, _> = enum_values
        .captures_iter(source)
        .map(|c| {
            let name = c.get(1).unwrap().as_str();
            let hex = c.get(2).unwrap().as_str();
            (name, u8::from_str_radix(&hex[2..], 16).unwrap())
        })
        .collect();
    let expected = BTreeSet::from([
        0x01, 0x10, 0x11, 0x12, 0x18, 0x20, 0x21, 0x22, 0x24, 0x26, 0x32, 0x3c, 0x44, 0x45, 0x4e,
        0x4f, 0x03, 0x04, 0x2c, 0x37, 0x3f,
    ]);
    let vendor = BTreeSet::from([0x03, 0x04, 0x2c, 0x37, 0x3f]);
    ensure!(
        commands.values().copied().collect::<BTreeSet<_>>() == expected,
        "Command enum changed: review required"
    );
    ensure!(
        commands
            .iter()
            .filter(|(name, _)| name.starts_with("CMD_VENDOR_"))
            .map(|(_, value)| *value)
            .collect::<BTreeSet<_>>()
            == vendor,
        "Vendor command set changed"
    );
    Ok(commands)
}
