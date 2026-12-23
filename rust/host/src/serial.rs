use anyhow::{Context, Result, ensure};
use chrono::Utc;
use clap::Args;
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Args, Clone)]
pub struct Capture {
    #[arg(long, default_value = "/dev/cu.usbmodem101")]
    pub port: String,
    #[arg(long, default_value = "results/baseline.log")]
    pub output: PathBuf,
    #[arg(long, default_value_t = 90.0)]
    pub seconds: f64,
    #[arg(long)]
    pub record: bool,
    #[arg(long, default_value = "PLAYER_MENU,HOME")]
    pub until: String,
    #[arg(long)]
    pub require_elf: Option<String>,
    #[arg(long, default_value_t = 0.0)]
    pub follow_seconds: f64,
    #[arg(long)]
    pub follow_until: Option<String>,
}

impl Capture {
    pub fn run(&self) -> Result<()> {
        ensure!(
            self.follow_seconds.is_finite() && (0.0..=600.0).contains(&self.follow_seconds),
            "follow-seconds must be 0..600"
        );
        ensure!(
            self.seconds.is_finite() && self.seconds >= 0.0,
            "seconds must be finite and nonnegative"
        );
        ensure!(
            !self.record
                || (self.require_elf.is_none()
                    && self.follow_seconds == 0.0
                    && self.follow_until.is_none()),
            "record cannot be combined with startup/follow verification"
        );
        if let Some(parent) = self.output.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        let mut log = OpenOptions::new()
            .create(true)
            .write(true)
            .append(self.record)
            .truncate(!self.record)
            .open(&self.output)?;
        let stop = Arc::new(AtomicBool::new(false));
        if self.record {
            signal_hook::flag::register(signal_hook::consts::SIGINT, stop.clone())?;
            signal_hook::flag::register(signal_hook::consts::SIGTERM, stop.clone())?;
            event(&mut log, "RECORDING")?;
        }
        let mut deadline = Instant::now()
            .checked_add(Duration::try_from_secs_f64(self.seconds)?)
            .context("capture time too long")?;
        let mut port: Option<Box<dyn serialport::SerialPort>> = None;
        let mut pending = Vec::new();
        let mut identity = self.require_elf.is_none();
        let mut ready = false;
        let mut buffer = [0; 4096];
        while !stop.load(Ordering::Relaxed) && (self.record || Instant::now() < deadline) {
            if port.is_none() {
                match serialport::new(&self.port, 115200)
                    .timeout(Duration::from_millis(250))
                    .dtr_on_open(false)
                    .open()
                {
                    Ok(mut opened) => {
                        if opened.write_request_to_send(false).is_err() {
                            thread::sleep(Duration::from_millis(100));
                            continue;
                        }
                        port = Some(opened);
                        if self.record {
                            event(&mut log, "CONNECTED")?;
                        }
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(100));
                        continue;
                    }
                }
            }
            match port.as_mut().unwrap().read(&mut buffer) {
                Ok(0) => continue,
                Ok(count) => pending.extend_from_slice(&buffer[..count]),
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                    ) =>
                {
                    continue;
                }
                Err(_) => {
                    port = None;
                    pending.clear();
                    if self.record {
                        event(&mut log, "DISCONNECTED")?;
                    }
                    thread::sleep(Duration::from_millis(100));
                    continue;
                }
            }
            while let Some(end) = pending.iter().position(|&byte| byte == b'\n') {
                let raw: Vec<_> = pending.drain(..=end).collect();
                let line = String::from_utf8_lossy(&raw[..end]);
                let line = line.trim_end_matches('\r');
                println!("{line}");
                writeln!(log, "{line}")?;
                log.flush()?;
                if self.record {
                    continue;
                }
                if line.contains("ELF file SHA256:")
                    && self
                        .require_elf
                        .as_ref()
                        .is_some_and(|hash| line.contains(hash))
                {
                    identity = true;
                }
                ensure!(
                    ![
                        "Stopped on error:",
                        "refusing automatic start",
                        "VENDOR_ERROR"
                    ]
                    .iter()
                    .any(|m| line.contains(m)),
                    "firmware reported an error"
                );
                if ready
                    && self
                        .follow_until
                        .as_ref()
                        .is_some_and(|marker| line.contains(marker))
                {
                    return Ok(());
                }
                if !ready && line.contains(&self.until) {
                    ensure!(
                        identity,
                        "ready marker without required new ELF identity; startup unverified"
                    );
                    ready = true;
                    println!(
                        "CAPTURE_READY: reached {}; required ELF={}",
                        self.until,
                        self.require_elf.as_deref().unwrap_or("not requested")
                    );
                    if self.follow_seconds == 0.0 {
                        return Ok(());
                    }
                    deadline = Instant::now() + Duration::from_secs_f64(self.follow_seconds);
                }
            }
        }
        if self.record {
            event(&mut log, "STOPPED")?;
        } else if ready {
            println!("CAPTURE_FOLLOW_TIMEOUT: startup verified; observation window ended");
        } else {
            anyhow::bail!("Capture timeout: requested log marker was not observed");
        }
        Ok(())
    }
}

fn event(log: &mut impl Write, name: &str) -> Result<()> {
    let line = format!(
        "CAPTURE_{name},utc,{},pid,{}",
        Utc::now().to_rfc3339(),
        std::process::id()
    );
    println!("{line}");
    writeln!(log, "{line}")?;
    log.flush()?;
    Ok(())
}
