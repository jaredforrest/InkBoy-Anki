use crate::root;
use anyhow::{Context, Result, ensure};
use clap::Args;
use serde_json::json;
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const SIZES: [u32; 12] = [10, 12, 14, 16, 18, 20, 24, 28, 32, 40, 48, 64];

#[derive(Args)]
pub struct Provision {
    sd: PathBuf,
    #[arg(long)]
    assets: Option<PathBuf>,
    #[arg(long)]
    key_file: Option<PathBuf>,
    #[arg(long, default_value = "GMT0BST,M3.5.0/1,M10.5.0/2")]
    timezone: String,
    #[arg(long)]
    replace: bool,
}

fn prompt(label: &str) -> Result<String> {
    print!("{label}");
    io::stdout().flush()?;
    let mut value = String::new();
    io::stdin().read_line(&mut value)?;
    Ok(value.trim_end_matches(['\r', '\n']).to_owned())
}

fn login(username: &str, password: &str) -> Result<String> {
    let mut random = [0u8; 8];
    getrandom::fill(&mut random)
        .map_err(|err| anyhow::anyhow!("cannot create sync session: {err}"))?;
    let session: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let header = format!(
        "anki-sync: {}",
        json!({"v":11,"k":"","s":session,"c":"InkBoy-dev"})
    );
    let body =
        zstd::stream::encode_all(json!({"u":username,"p":password}).to_string().as_bytes(), 3)?;
    // Send credentials only via stdin. The URL and non-secret protocol header
    // are the only request details visible in process arguments.
    let mut child = Command::new("curl")
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--max-time",
            "60",
            "--proto",
            "=https",
            "--header",
            &header,
            "--data-binary",
            "@-",
            "https://sync.ankiweb.net/sync/hostKey",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .context("login stdin")?
        .write_all(&body)?;
    let response = child.wait_with_output()?;
    ensure!(response.status.success(), "AnkiWeb login failed");
    let mut decoded = Vec::new();
    zstd::stream::read::Decoder::new(response.stdout.as_slice())?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut decoded)?;
    ensure!(decoded.len() <= 1024 * 1024, "AnkiWeb response too large");
    let reply: serde_json::Value = serde_json::from_slice(&decoded)?;
    let key = reply["key"].as_str().context("missing AnkiWeb key")?;
    ensure!(!key.is_empty(), "empty AnkiWeb key");
    Ok(key.to_owned())
}

fn extract(archive: &Path, sd: &Path, name: &str) -> Result<()> {
    let output = Command::new("unzip")
        .arg("-p")
        .arg(archive)
        .arg(name)
        .output()?;
    ensure!(
        output.status.success() && !output.stdout.is_empty(),
        "missing asset {name}"
    );
    let destination = sd.join(name);
    let parent = destination
        .parent()
        .context("asset has no parent directory")?;
    fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(&output.stdout)?;
    temporary.as_file().sync_all()?;
    temporary.persist(destination)?;
    Ok(())
}

impl Provision {
    fn fields(&self, target: &Path) -> Result<[(&'static str, String, usize); 4]> {
        let old: HashMap<String, String> = if target.exists() {
            fs::read_to_string(target)?
                .lines()
                .filter(|line| !line.starts_with('#'))
                .filter_map(|line| line.split_once('='))
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect()
        } else {
            HashMap::new()
        };
        let ssid = match old.get("ssid").filter(|s| !s.is_empty()) {
            Some(value) => value.clone(),
            None => prompt("Wi-Fi network name: ")?,
        };
        let password = match old.get("password") {
            Some(value) => value.clone(),
            None => rpassword::prompt_password("Wi-Fi password: ")?,
        };
        let key = if let Some(path) = &self.key_file {
            fs::read_to_string(path)?.trim().to_owned()
        } else {
            login(
                &prompt("AnkiWeb email: ")?,
                &rpassword::prompt_password("AnkiWeb password: ")?,
            )?
        };
        let fields = [
            ("ssid", ssid, 32),
            ("password", password, 64),
            ("key", key, 128),
            ("timezone", self.timezone.clone(), 95),
        ];
        Ok(fields)
    }

    pub fn run(&self) -> Result<()> {
        ensure!(self.sd.is_dir(), "SD card mount directory not found");
        let directory = self.sd.join("inkboy");
        fs::create_dir_all(&directory)?;
        let target = directory.join("standalone.cfg");
        ensure!(
            !target.exists() || self.replace,
            "standalone configuration already exists; use --replace to update it"
        );
        let fields = self.fields(&target)?;
        for (field, value, maximum) in &fields {
            ensure!(
                (!value.is_empty() || *field == "password")
                    && value.len() <= *maximum
                    && !value.contains(['\r', '\n', '\0']),
                "invalid {field}"
            );
        }
        let archive = self
            .assets
            .clone()
            .unwrap_or_else(|| root().join("dist/inkboy-standalone-sd-assets.zip"));
        for size in SIZES {
            extract(&archive, &self.sd, &format!("inkboy/fonts/font-{size}.ibf"))?;
        }
        extract(&archive, &self.sd, "inkboy/fonts/OFL.txt")?;
        let mut temporary = tempfile::NamedTempFile::new_in(&directory)?;
        for (key, value, _) in fields {
            writeln!(temporary, "{key}={value}")?;
        }
        temporary.as_file().sync_all()?;
        temporary.persist(target)?;
        println!("Standalone configuration and font assets prepared.");
        Ok(())
    }
}
