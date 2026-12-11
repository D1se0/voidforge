//! Wipe engine: runs the passes of a method over a [`Target`], verifies, checkpoints and reports.
use super::method::{Method, PassSpec};
use super::prng;
use super::target::{AlignedBuf, Target};
use crate::safety::{Authorization, Mode, Operation};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VerifyMode {
    None,
    /// Full read-back of the last pass (also yields the SHA-256 of the final content).
    LastPass,
    /// Full read-back after every pass.
    EveryPass,
    /// Statistical: first, last and N random blocks of the last pass.
    Sample(u32),
}

#[derive(Debug, Clone)]
pub struct WipeOptions {
    pub method: Method,
    pub block_size: usize,
    pub verify: VerifyMode,
    pub retries: u32,
    pub checkpoint: Option<PathBuf>,
    pub checkpoint_every: u64,
    pub max_failed_blocks: usize,
}

impl WipeOptions {
    pub fn new(method: Method) -> Self {
        WipeOptions {
            method,
            block_size: 1 << 20,
            verify: VerifyMode::LastPass,
            retries: 2,
            checkpoint: None,
            checkpoint_every: 64 << 20,
            max_failed_blocks: 1000,
        }
    }
}

#[derive(Default, Clone)]
pub struct WipeControl {
    paused: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
}
impl WipeControl {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst)
    }
    pub fn resume(&self) {
        self.paused.store(false, Ordering::SeqCst)
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst)
    }
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Writing,
    Verifying,
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub pass: usize,
    pub passes: usize,
    pub phase: Phase,
    pub pass_label: String,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub overall_percent: f64,
    pub mb_per_s: f64,
    pub eta_secs: Option<u64>,
    pub failed_blocks: usize,
    pub paused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Completed,
    CompletedWithErrors,
    Cancelled,
    Aborted(String),
    DryRun,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailedBlock {
    pub offset: u64,
    pub len: u64,
    pub pass: usize,
    pub op: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verification {
    pub mode: VerifyMode,
    pub performed: bool,
    pub ok: bool,
    pub checked_bytes: u64,
    pub mismatched_blocks: u64,
    pub first_mismatches: Vec<u64>,
    /// SHA-256 of the full device content read back after the last pass (full verification only).
    pub final_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WipeReport {
    pub status: Status,
    pub method: String,
    pub passes: usize,
    pub size_bytes: u64,
    pub bytes_written: u64,
    pub duration_ms: u128,
    pub avg_mb_per_s: f64,
    pub direct_io: bool,
    pub verification: Verification,
    pub failed_blocks: Vec<FailedBlock>,
    pub dry_run: bool,
    pub resumed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    pub version: u32,
    pub device_path: String,
    pub size: u64,
    pub method: Method,
    pub passes: Vec<PassSpec>,
    pub regions: Vec<(u64, u64)>,
    pub block_size: usize,
    pub pass_index: usize,
    pub phase: Phase,
    pub bytes_done: u64,
    pub failed_blocks: Vec<FailedBlock>,
    pub bytes_written: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum WipeError {
    #[error("not authorized: {0}")]
    NotAuthorized(String),
    #[error("checkpoint does not match this operation: {0}")]
    ResumeMismatch(String),
    #[error("io: {0}")]
    Io(String),
}

pub fn load_checkpoint(path: &Path) -> Result<Checkpoint, WipeError> {
    let s = std::fs::read_to_string(path).map_err(|e| WipeError::Io(e.to_string()))?;
    serde_json::from_str(&s).map_err(|e| WipeError::Io(format!("corrupt checkpoint: {e}")))
}

fn save_checkpoint(path: &Path, c: &Checkpoint) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let f = std::fs::File::create(&tmp)?;
        serde_json::to_writer(&f, c).map_err(io::Error::other)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

fn is_fatal(e: &io::Error) -> bool {
    use io::ErrorKind::*;
    matches!(
        e.kind(),
        NotFound | BrokenPipe | PermissionDenied | ConnectionAborted | Unsupported | InvalidInput
    ) || matches!(e.raw_os_error(), Some(6 | 19 | 28 | 30 | 108))
}

enum Interrupt {
    Cancelled,
    Fatal(String),
}

struct Runner<'a> {
    target: &'a mut dyn Target,
    ctrl: &'a WipeControl,
    cb: &'a mut dyn FnMut(&Progress),
    opts: &'a WipeOptions,
    cp: Checkpoint,
    start: Instant,
    paused_for: Duration,
    work_total: u64,
    work_done: u64,
    last_cb: Instant,
    since_cp: u64,
    mismatches: Vec<u64>,
    mismatched_blocks: u64,
    checked: u64,
    final_hash: Option<String>,
}

impl Runner<'_> {
    fn progress(&mut self, force: bool, label: &str) {
        if !force && self.last_cb.elapsed() < Duration::from_millis(100) {
            return;
        }
        self.last_cb = Instant::now();
        let el = (self.start.elapsed().saturating_sub(self.paused_for))
            .as_secs_f64()
            .max(1e-6);
        let speed = self.work_done as f64 / el;
        let remaining = self.work_total.saturating_sub(self.work_done);
        let p = Progress {
            pass: (self.cp.pass_index + 1).min(self.cp.passes.len()),
            passes: self.cp.passes.len(),
            phase: self.cp.phase,
            pass_label: label.to_string(),
            bytes_done: self.cp.bytes_done,
            bytes_total: self.cp.regions.iter().map(|r| r.1).sum(),
            overall_percent: if self.work_total == 0 {
                100.0
            } else {
                100.0 * self.work_done as f64 / self.work_total as f64
            },
            mb_per_s: speed / 1e6,
            eta_secs: if speed > 0.0 {
                Some((remaining as f64 / speed) as u64)
            } else {
                None
            },
            failed_blocks: self.cp.failed_blocks.len(),
            paused: self.ctrl.is_paused(),
        };
        (self.cb)(&p);
    }

    fn save(&self) {
        if let Some(p) = &self.opts.checkpoint {
            let _ = save_checkpoint(p, &self.cp);
        }
    }

    fn gate(&mut self, label: &str) -> Result<(), Interrupt> {
        if self.ctrl.is_cancelled() {
            self.save();
            return Err(Interrupt::Cancelled);
        }
        if self.ctrl.is_paused() {
            self.save();
            let t = Instant::now();
            self.progress(true, label);
            while self.ctrl.is_paused() && !self.ctrl.is_cancelled() {
                std::thread::sleep(Duration::from_millis(20));
            }
            self.paused_for += t.elapsed();
            if self.ctrl.is_cancelled() {
                self.save();
                return Err(Interrupt::Cancelled);
            }
        }
        Ok(())
    }

    fn record_failed(&mut self, offset: u64, len: u64, op: &str) -> Result<(), Interrupt> {
        let pass = self.cp.pass_index + 1;
        if let Some(last) = self.cp.failed_blocks.last_mut() {
            if last.pass == pass && last.op == op && last.offset + last.len == offset {
                last.len += len;
                return Ok(());
            }
        }
        self.cp.failed_blocks.push(FailedBlock {
            offset,
            len,
            pass,
            op: op.into(),
        });
        if self.cp.failed_blocks.len() > self.opts.max_failed_blocks {
            self.save();
            return Err(Interrupt::Fatal(
                "too many bad blocks; device is failing".into(),
            ));
        }
        Ok(())
    }

    fn write_retry(&mut self, abs: u64, data: &[u8]) -> Result<bool, Interrupt> {
        for _ in 0..=self.opts.retries {
            match self.target.write_at(abs, data) {
                Ok(()) => return Ok(true),
                Err(e) if is_fatal(&e) => {
                    self.save();
                    return Err(Interrupt::Fatal(format!(
                        "device error at offset {abs}: {e}"
                    )));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(1)),
            }
        }
        Ok(false)
    }

    fn write_block(&mut self, abs: u64, data: &[u8]) -> Result<(), Interrupt> {
        if self.write_retry(abs, data)? {
            return Ok(());
        }
        // Sector-wise fallback to isolate the bad sectors.
        let step = (self.target.granularity().max(512)) as usize;
        for (i, ch) in data.chunks(step).enumerate() {
            let off = abs + (i * step) as u64;
            if !self.write_retry(off, ch)? {
                self.record_failed(off, ch.len() as u64, "write")?;
            }
        }
        Ok(())
    }

    /// Walks the regions of the current pass from `start`, calling `f(abs, len)` per block.
    fn blocks(regions: &[(u64, u64)], bs: u64, start: u64) -> Vec<(u64, u64, u64)> {
        // (abs, len, done_after) — materialised lazily would be nicer; block lists are small relative to I/O.
        let mut out = Vec::new();
        let (mut skip, mut done) = (start, start);
        for &(rs, rl) in regions {
            if skip >= rl {
                skip -= rl;
                continue;
            }
            let mut off = skip;
            skip = 0;
            while off < rl {
                let len = bs.min(rl - off);
                done += len;
                out.push((rs + off, len, done));
                off += len;
            }
        }
        out
    }

    fn write_pass(&mut self, spec: &PassSpec, buf: &mut AlignedBuf) -> Result<(), Interrupt> {
        let label = spec.label();
        let bs = self.cp.block_size as u64;
        let regions = self.cp.regions.clone();
        let mut done_prev = self.cp.bytes_done;
        for (abs, len, done_after) in Self::blocks(&regions, bs, self.cp.bytes_done) {
            self.gate(&label)?;
            let b = &mut buf[..len as usize];
            spec.fill(abs, b);
            self.write_block(abs, b)?;
            let step = done_after - done_prev;
            done_prev = done_after;
            self.cp.bytes_done = done_after;
            self.cp.bytes_written += step;
            self.work_done += step;
            self.since_cp += step;
            if self.since_cp >= self.opts.checkpoint_every {
                self.since_cp = 0;
                self.save();
            }
            self.progress(false, &label);
        }
        if let Err(e) = self.target.flush() {
            self.save();
            return Err(Interrupt::Fatal(format!("flush failed: {e}")));
        }
        Ok(())
    }

    fn verify_pass(
        &mut self,
        spec: &PassSpec,
        buf: &mut AlignedBuf,
        sample: Option<u32>,
        want_hash: bool,
    ) -> Result<(), Interrupt> {
        let label = format!("verify {}", spec.label());
        let bs = self.cp.block_size as u64;
        let regions = self.cp.regions.clone();
        let all = Self::blocks(&regions, bs, self.cp.bytes_done);
        let list: Vec<(u64, u64, u64)> = match sample {
            None => all,
            Some(n) => {
                let total = all.len();
                let mut idx = vec![0usize, total.saturating_sub(1)];
                let mut r = [0u8; 8];
                for i in 0..n as u64 {
                    prng::fill(&prng::random_seed(), i * 8, &mut r);
                    idx.push((u64::from_le_bytes(r) % total.max(1) as u64) as usize);
                }
                idx.sort_unstable();
                idx.dedup();
                idx.into_iter()
                    .filter(|&i| i < total)
                    .map(|i| all[i])
                    .collect()
            }
        };
        let mut hasher = want_hash.then(Sha256::new);
        let mut exp = vec![0u8; bs as usize];
        let sampled = sample.is_some();
        let mut done_prev = self.cp.bytes_done;
        for (abs, len, done_after) in list {
            self.gate(&label)?;
            let n = len as usize;
            spec.fill(abs, &mut exp[..n]);
            match self.target.read_at(abs, &mut buf[..n]) {
                Ok(()) => {
                    if buf[..n] != exp[..n] {
                        self.mismatched_blocks += 1;
                        if self.mismatches.len() < 100 {
                            let first = buf[..n]
                                .iter()
                                .zip(&exp[..n])
                                .position(|(a, b)| a != b)
                                .unwrap_or(0) as u64;
                            self.mismatches.push(abs + first);
                        }
                    }
                    if let Some(h) = hasher.as_mut() {
                        h.update(&buf[..n]);
                    }
                }
                Err(e) if is_fatal(&e) => {
                    self.save();
                    return Err(Interrupt::Fatal(format!("read error at offset {abs}: {e}")));
                }
                Err(_) => {
                    self.mismatched_blocks += 1;
                    if self.mismatches.len() < 100 {
                        self.mismatches.push(abs);
                    }
                    self.record_failed(abs, len, "read")?;
                }
            }
            self.checked += len;
            if !sampled {
                let step = done_after - done_prev;
                done_prev = done_after;
                self.cp.bytes_done = done_after;
                self.work_done += step;
                self.since_cp += step;
                if self.since_cp >= self.opts.checkpoint_every {
                    self.since_cp = 0;
                    self.save();
                }
            }
            self.progress(false, &label);
        }
        if let Some(h) = hasher {
            self.final_hash = Some(hex::encode(h.finalize()));
        }
        Ok(())
    }

    fn run(&mut self, buf: &mut AlignedBuf) -> Result<(), Interrupt> {
        let n = self.cp.passes.len();
        let verify = self.opts.verify;
        while self.cp.pass_index < n {
            let i = self.cp.pass_index;
            let spec = self.cp.passes[i].clone();
            let last = i + 1 == n;
            let full_verify = match verify {
                VerifyMode::EveryPass => true,
                VerifyMode::LastPass => last,
                _ => false,
            };
            if self.cp.phase == Phase::Writing {
                self.write_pass(&spec, buf)?;
                self.cp.phase = Phase::Verifying;
                self.cp.bytes_done = 0;
                self.save();
            }
            if full_verify {
                self.verify_pass(&spec, buf, None, last)?;
            } else if last {
                if let VerifyMode::Sample(k) = verify {
                    self.cp.bytes_done = 0;
                    self.verify_pass(&spec, buf, Some(k), false)?;
                }
            }
            self.cp.pass_index += 1;
            self.cp.phase = Phase::Writing;
            self.cp.bytes_done = 0;
            self.save();
        }
        self.progress(true, "done");
        Ok(())
    }
}

/// Runs a wipe. Requires an [`Authorization`] in `Real` mode for a `Wipe` operation; in `DryRun`
/// mode nothing is read or written and a plan-only report is returned.
pub fn run_wipe(
    target: &mut dyn Target,
    auth: &Authorization,
    opts: &WipeOptions,
    ctrl: &WipeControl,
    resume: Option<Checkpoint>,
    cb: &mut dyn FnMut(&Progress),
) -> Result<WipeReport, WipeError> {
    if auth.operation != Operation::Wipe {
        return Err(WipeError::NotAuthorized(
            "authorization is not for a wipe".into(),
        ));
    }
    let size = target.size();
    let regions = opts.method.regions(size);
    let region_bytes: u64 = regions.iter().map(|r| r.1).sum();
    let passes = opts.method.passes();
    let mk_ver = |mode, performed, ok| Verification {
        mode,
        performed,
        ok,
        checked_bytes: 0,
        mismatched_blocks: 0,
        first_mismatches: vec![],
        final_sha256: None,
    };

    if auth.mode != Mode::Real {
        return Ok(WipeReport {
            status: Status::DryRun,
            method: opts.method.info().id.into(),
            passes: passes.len(),
            size_bytes: size,
            bytes_written: 0,
            duration_ms: 0,
            avg_mb_per_s: 0.0,
            direct_io: false,
            verification: mk_ver(opts.verify, false, true),
            failed_blocks: vec![],
            dry_run: true,
            resumed: false,
        });
    }
    if opts.block_size == 0 || !opts.block_size.is_multiple_of(4096) {
        return Err(WipeError::Io(
            "block size must be a positive multiple of 4096".into(),
        ));
    }

    let resumed = resume.is_some();
    let cp = match resume {
        Some(c) => {
            if c.device_path != auth.device_path
                || c.size != size
                || c.method != opts.method
                || c.block_size != opts.block_size
            {
                return Err(WipeError::ResumeMismatch(
                    "device, size, method or block size differ".into(),
                ));
            }
            c
        }
        None => Checkpoint {
            version: 1,
            device_path: auth.device_path.clone(),
            size,
            method: opts.method.clone(),
            passes,
            regions: regions.clone(),
            block_size: opts.block_size,
            pass_index: 0,
            phase: Phase::Writing,
            bytes_done: 0,
            failed_blocks: vec![],
            bytes_written: 0,
        },
    };
    let n = cp.passes.len() as u64;
    let verified_passes = match opts.verify {
        VerifyMode::None | VerifyMode::Sample(_) => 0,
        VerifyMode::LastPass => 1,
        VerifyMode::EveryPass => n,
    };
    let work_total = region_bytes * (n + verified_passes);
    // Work already done before resume (so the percentage is honest).
    let work_done: u64 = {
        let per = region_bytes;
        let mut w = 0;
        for i in 0..cp.pass_index as u64 {
            w += per;
            if matches!(opts.verify, VerifyMode::EveryPass)
                || (i + 1 == n && matches!(opts.verify, VerifyMode::LastPass))
            {
                w += per;
            }
        }
        w + cp.bytes_done
    };
    let mut buf = AlignedBuf::new(opts.block_size);
    let mut r = Runner {
        target,
        ctrl,
        cb,
        opts,
        cp,
        start: Instant::now(),
        paused_for: Duration::ZERO,
        work_total,
        work_done,
        last_cb: Instant::now() - Duration::from_secs(1),
        since_cp: 0,
        mismatches: vec![],
        mismatched_blocks: 0,
        checked: 0,
        final_hash: None,
    };
    let res = r.run(&mut buf);
    let dur = r.start.elapsed();
    let secs = dur.as_secs_f64().max(1e-6);
    let status = match res {
        Ok(()) => {
            if r.cp.failed_blocks.is_empty() && r.mismatched_blocks == 0 {
                Status::Completed
            } else {
                Status::CompletedWithErrors
            }
        }
        Err(Interrupt::Cancelled) => Status::Cancelled,
        Err(Interrupt::Fatal(m)) => Status::Aborted(m),
    };
    if status == Status::Completed || status == Status::CompletedWithErrors {
        if let Some(p) = &opts.checkpoint {
            let _ = std::fs::remove_file(p);
        }
    }
    let performed = !matches!(opts.verify, VerifyMode::None) && r.checked > 0;
    let mut verification = mk_ver(opts.verify, performed, r.mismatched_blocks == 0);
    verification.checked_bytes = r.checked;
    verification.mismatched_blocks = r.mismatched_blocks;
    verification.first_mismatches = r.mismatches.clone();
    verification.final_sha256 = r.final_hash.clone();
    Ok(WipeReport {
        status,
        method: opts.method.info().id.into(),
        passes: r.cp.passes.len(),
        size_bytes: size,
        bytes_written: r.cp.bytes_written,
        duration_ms: dur.as_millis(),
        avg_mb_per_s: r.cp.bytes_written as f64 / secs / 1e6,
        direct_io: r.target.is_direct(),
        verification,
        failed_blocks: r.cp.failed_blocks.clone(),
        dry_run: false,
        resumed,
    })
}
