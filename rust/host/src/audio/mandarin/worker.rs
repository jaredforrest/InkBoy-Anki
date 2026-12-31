use super::{
    AtomicUsize, BufRead, BufReader, Command, Context, Mandarin, Ordering, Path, PathBuf, Result,
    Stdio, Write, ensure, fs,
};
impl Mandarin {
    pub(super) fn generate(
        &self,
        root: &Path,
        model: &Path,
        worker: &Path,
        pending: &[(PathBuf, String)],
        jobs: usize,
    ) -> Result<usize> {
        let next = AtomicUsize::new(0);
        let done = AtomicUsize::new(0);
        let run = || -> Result<()> { self.run_worker(root, model, worker, pending, &next, &done) };
        std::thread::scope(|scope| -> Result<()> {
            let handles: Vec<_> = (0..jobs).map(|_| scope.spawn(run)).collect();
            for h in handles {
                h.join()
                    .map_err(|_| anyhow::anyhow!("Mandarin worker panicked"))??;
            }
            Ok(())
        })?;
        Ok(pending.len())
    }

    fn run_worker(
        &self,
        root: &Path,
        model: &Path,
        worker: &Path,
        pending: &[(PathBuf, String)],
        next: &AtomicUsize,
        done: &AtomicUsize,
    ) -> Result<()> {
        let dir = tempfile::tempdir_in(root)?;
        let wav = dir.path().canonicalize()?.join("voice.wav");
        let pcm = dir.path().join("voice.pcm");
        let mut child = Command::new(worker)
            .current_dir(model)
            .arg(self.kokoro_voice.to_string())
            .arg(&wav)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("starting inkboy-kokoro")?;
        let result = (|| -> Result<()> {
            let mut input = child
                .stdin
                .take()
                .context("missing Mandarin worker input")?;
            let mut replies = BufReader::new(
                child
                    .stdout
                    .take()
                    .context("missing Mandarin worker output")?,
            );
            while let Some((path, text)) = pending.get(next.fetch_add(1, Ordering::Relaxed)) {
                writeln!(input, "{text}")?;
                let mut reply = String::new();
                replies.read_line(&mut reply)?;
                ensure!(
                    reply.trim() == "ok",
                    "Mandarin synthesis failed for {}",
                    path.display()
                );
                super::super::convert(&wav, &pcm)?;
                fs::remove_file(&wav)?;
                fs::rename(&pcm, path)?;
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                if n.is_multiple_of(100) || n == pending.len() {
                    eprintln!("Mandarin: {n}/{}", pending.len());
                }
            }
            Ok(())
        })();
        let status = child.wait()?;
        result?;
        ensure!(status.success(), "Mandarin worker failed: {status}");
        Ok(())
    }
}
