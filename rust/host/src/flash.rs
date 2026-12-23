use crate::{root, run, serial::Capture};
use anyhow::{Context, Result, ensure};
use clap::Args;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Args)]
pub struct Flash {
    #[arg(long)]
    build_dir: Option<PathBuf>,
    #[arg(long, default_value = "/dev/cu.usbmodem101")]
    port: String,
    #[arg(long)]
    previous_app: Option<PathBuf>,
    #[arg(long)]
    log: Option<PathBuf>,
    #[arg(long, default_value = "PLAYER_MENU,HOME")]
    until: String,
    #[arg(long, default_value_t = 0.0)]
    observe_seconds: f64,
    #[arg(long)]
    observe_until: Option<String>,
}

fn number(value: &Value) -> Result<u32> {
    let text = value
        .as_str()
        .context("expected hexadecimal partition offset")?;
    Ok(u32::from_str_radix(text.trim_start_matches("0x"), 16)?)
}
fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key]
        .as_str()
        .with_context(|| format!("missing metadata key {key}"))
}
fn single_slot(table: &[u8], offset: u32) -> Result<u32> {
    let mut entries = Vec::new();
    for entry in table.chunks_exact(32) {
        if u16::from_le_bytes([entry[0], entry[1]]) != 0x50aa {
            continue;
        }
        let start = u32::from_le_bytes(entry[4..8].try_into()?);
        let size = u32::from_le_bytes(entry[8..12].try_into()?);
        let flags = u32::from_le_bytes(entry[28..32].try_into()?);
        entries.push((entry[2], entry[3], start, size, flags));
    }
    let apps: Vec<_> = entries.iter().filter(|entry| entry.0 == 0).collect();
    ensure!(
        offset == 0x10000 && apps.len() == 1,
        "expected exactly one unencrypted factory or ota_0 app at 0x10000"
    );
    let (_, subtype, start, size, flags) = *apps[0];
    ensure!(
        matches!(subtype, 0 | 0x10) && start == offset && flags == 0,
        "unexpected application partition"
    );
    ensure!(
        size != 0 && size % 4096 == 0,
        "invalid application partition size"
    );
    let app_end = start
        .checked_add(size)
        .context("invalid application partition end")?;
    for (kind, _, data_start, data_size, _) in entries {
        if kind != 0 {
            let end = data_start
                .checked_add(data_size)
                .context("invalid data partition end")?;
            ensure!(
                data_start >= app_end || start >= end,
                "application partition overlaps data"
            );
        }
    }
    Ok(size)
}

fn esptool(port: &str) -> Command {
    // Espressif's external flashing tool remains part of its SDK.
    let mut command =
        Command::new(std::env::var_os("INKBOY_ESPTOOL").unwrap_or_else(|| "esptool".into()));
    command.args(["--chip", "esp32s3", "--port", port, "--baud", "460800"]);
    command
}

impl Flash {
    pub fn run(&self) -> Result<()> {
        ensure!(
            self.observe_seconds.is_finite() && (0.0..=600.0).contains(&self.observe_seconds),
            "observe-seconds must be 0..600"
        );
        let build = self
            .build_dir
            .clone()
            .unwrap_or_else(|| root().join("build"))
            .canonicalize()?;
        let meta: Value = serde_json::from_slice(&fs::read(build.join("flasher_args.json"))?)?;
        ensure!(
            text(&meta["extra_esptool_args"], "chip")? == "esp32s3",
            "expected ESP32-S3 build"
        );
        let app = build.join(text(&meta["app"], "file")?);
        let table = build.join(text(&meta["partition-table"], "file")?);
        let offset = number(&meta["app"]["offset"])?;
        let slot_size = single_slot(&fs::read(&table)?, offset)? as usize;
        let image = fs::metadata(&app)?.len() as usize;
        ensure!(
            image != 0 && image.div_ceil(4096) * 4096 <= slot_size,
            "app does not fit completely within application partition"
        );
        let elf_hash = format!("{:x}", Sha256::digest(fs::read(app.with_extension("elf"))?));
        let elf_hash = &elf_hash[..8];
        let mut check = esptool(&self.port);
        check
            .args([
                "--after",
                "no-reset",
                "verify-flash",
                text(&meta["partition-table"], "offset")?,
            ])
            .arg(table);
        if let Some(previous) = &self.previous_app {
            check
                .arg(format!("{offset:#x}"))
                .arg(previous.canonicalize()?);
        }
        run(&mut check).context("pre-flash verification failed; nothing was written")?;
        run(esptool(&self.port)
            .args([
                "--before",
                "no-reset",
                "--after",
                "watchdog-reset",
                "write-flash",
            ])
            .arg(format!("{offset:#x}"))
            .arg(&app))?;
        let log = self
            .log
            .clone()
            .unwrap_or_else(|| root().join("build/flash-startup.log"));
        Capture {
            port: self.port.clone(),
            output: log.clone(),
            seconds: 35.0,
            record: false,
            until: self.until.clone(),
            require_elf: Some(elf_hash.to_owned()),
            follow_seconds: self.observe_seconds,
            follow_until: self.observe_until.clone(),
        }
        .run()?;
        ensure!(
            fs::read_to_string(log)?
                .lines()
                .any(|line| line.contains("ELF file SHA256:") && line.contains(elf_hash)),
            "startup identity unverified"
        );
        println!(
            "FLASH_READY: new app {elf_hash} booted and reached {}; no power cycle needed",
            self.until
        );
        Ok(())
    }
}

pub fn merge_image(build: &Path, destination: &Path) -> Result<()> {
    let build = build.canonicalize()?;
    let destination = if destination.is_absolute() {
        destination.to_path_buf()
    } else {
        std::env::current_dir()?.join(destination)
    };
    let meta: Value = serde_json::from_slice(&fs::read(build.join("flasher_args.json"))?)?;
    let mut command =
        Command::new(std::env::var_os("INKBOY_ESPTOOL").unwrap_or_else(|| "esptool".into()));
    command
        .current_dir(build)
        .args(["--chip", "esp32s3", "merge-bin", "-o"])
        .arg(destination);
    for arg in meta["write_flash_args"]
        .as_array()
        .context("missing write_flash_args")?
    {
        command.arg(arg.as_str().context("invalid flash argument")?);
    }
    let mut files: Vec<_> = meta["flash_files"]
        .as_object()
        .context("missing flash_files")?
        .iter()
        .collect();
    files.sort_by_key(|(offset, _)| {
        u32::from_str_radix(offset.trim_start_matches("0x"), 16).unwrap_or(u32::MAX)
    });
    for (offset, file) in files {
        command
            .arg(offset)
            .arg(file.as_str().context("invalid image path")?);
    }
    run(&mut command)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(kind: u8, subtype: u8, start: u32, size: u32) -> [u8; 32] {
        let mut result = [0; 32];
        result[..2].copy_from_slice(&0x50aau16.to_le_bytes());
        result[2] = kind;
        result[3] = subtype;
        result[4..8].copy_from_slice(&start.to_le_bytes());
        result[8..12].copy_from_slice(&size.to_le_bytes());
        result
    }
    #[test]
    fn rejects_ambiguous_and_overlapping_slots() {
        let valid = entry(0, 0, 0x10000, 0x300000);
        assert_eq!(single_slot(&valid, 0x10000).unwrap(), 0x300000);
        assert!(single_slot(&valid, 0x20000).is_err());
        let mut table = valid.to_vec();
        table.extend(entry(1, 2, 0x20000, 0x1000));
        assert!(single_slot(&table, 0x10000).is_err());
        table.truncate(32);
        table.extend(entry(0, 0x10, 0x310000, 0x300000));
        assert!(single_slot(&table, 0x10000).is_err());
    }
}
