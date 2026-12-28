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

use startup::Startup;
impl Capture {
    fn open_port(&self, log: &mut impl Write) -> Result<Option<Box<dyn serialport::SerialPort>>> {
        match serialport::new(&self.port, 115200)
            .timeout(Duration::from_millis(250))
            .dtr_on_open(false)
            .open()
        {
            Ok(mut opened) => {
                if opened.write_request_to_send(false).is_err() {
                    thread::sleep(Duration::from_millis(100));
                    return Ok(None);
                }

                if self.record {
                    event(log, "CONNECTED")?;
                }
                Ok(Some(opened))
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(100));
                return Ok(None);
            }
        }
    }
    fn start(&self) -> Result<(fs::File, Arc<AtomicBool>)> {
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
        Ok((log, stop))
    }
    fn lines(
        &self,
        pending: &mut Vec<u8>,
        log: &mut impl Write,
        status: &mut Startup,
    ) -> Result<bool> {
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
            if self.check_line(line, status)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
    pub fn run(&self) -> Result<()> {
        let (mut log, stop) = self.start()?;
        let deadline = Instant::now()
            .checked_add(Duration::try_from_secs_f64(self.seconds)?)
            .context("capture time too long")?;
        let mut port: Option<Box<dyn serialport::SerialPort>> = None;
        let mut pending = Vec::new();
        let mut status = Startup {
            identity: self.require_elf.is_none(),
            ready: false,
            deadline,
        };
        let mut buffer = [0; 4096];
        while !stop.load(Ordering::Relaxed) && (self.record || Instant::now() < status.deadline) {
            if port.is_none() {
                port = self.open_port(&mut log)?;
            }
            if !self.read_pending(&mut port, &mut buffer, &mut pending, &mut log)? {
                continue;
            }
            if self.lines(&mut pending, &mut log, &mut status)? {
                return Ok(());
            }
        }
        if self.record {
            event(&mut log, "STOPPED")?;
        } else if status.ready {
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
mod startup;
impl Capture {
    fn read_pending(
        &self,
        port: &mut Option<Box<dyn serialport::SerialPort>>,
        buffer: &mut [u8],
        pending: &mut Vec<u8>,
        log: &mut impl Write,
    ) -> Result<bool> {
        let Some(opened) = port.as_mut() else {
            return Ok(false);
        };
        match opened.read(buffer) {
            Ok(0) => return Ok(false),
            Ok(count) => pending.extend_from_slice(&buffer[..count]),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) =>
            {
                return Ok(false);
            }
            Err(_) => {
                *port = None;
                pending.clear();
                if self.record {
                    event(log, "DISCONNECTED")?;
                }
                thread::sleep(Duration::from_millis(100));
                return Ok(false);
            }
        }
        Ok(true)
    }
}
