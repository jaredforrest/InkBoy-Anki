use super::{Capture, Duration, Instant, Result, ensure};
pub(super) struct Startup {
    pub(super) identity: bool,
    pub(super) ready: bool,
    pub(super) deadline: Instant,
}

impl Capture {
    pub(super) fn check_line(&self, line: &str, status: &mut Startup) -> Result<bool> {
        if line.contains("ELF file SHA256:")
            && self
                .require_elf
                .as_ref()
                .is_some_and(|hash| line.contains(hash))
        {
            status.identity = true;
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
        if status.ready
            && self
                .follow_until
                .as_ref()
                .is_some_and(|marker| line.contains(marker))
        {
            return Ok(true);
        }
        if !status.ready && line.contains(&self.until) {
            ensure!(
                status.identity,
                "ready marker without required new ELF identity; startup unverified"
            );
            status.ready = true;
            println!(
                "CAPTURE_READY: reached {}; required ELF={}",
                self.until,
                self.require_elf.as_deref().unwrap_or("not requested")
            );
            if self.follow_seconds == 0.0 {
                return Ok(true);
            }
            status.deadline = Instant::now() + Duration::from_secs_f64(self.follow_seconds);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use super::*;

    #[test]
    fn require_elf_before_ready_and_observe_failures() {
        let capture = Capture {
            port: String::new(),
            output: PathBuf::new(),
            seconds: 3.0,
            record: false,
            until: "READY".into(),
            require_elf: Some("1234abcd".into()),
            follow_seconds: 2.0,
            follow_until: Some("DONE".into()),
        };
        let mut status = Startup {
            identity: false,
            ready: false,
            deadline: Instant::now(),
        };
        assert!(
            !capture
                .check_line("ELF file SHA256: deadbeef", &mut status)
                .unwrap()
        );
        assert!(capture.check_line("READY", &mut status).is_err());
        assert!(
            !capture
                .check_line("ELF file SHA256: 1234abcd", &mut status)
                .unwrap()
        );
        assert!(!capture.check_line("DONE", &mut status).unwrap());
        assert!(!capture.check_line("READY", &mut status).unwrap());
        assert!(status.ready);
        for error in [
            "Stopped on error:",
            "refusing automatic start",
            "VENDOR_ERROR",
        ] {
            assert!(capture.check_line(error, &mut status).is_err());
        }
        assert!(capture.check_line("DONE", &mut status).unwrap());
    }
}
