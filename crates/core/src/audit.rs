//! Append-only JSON Lines audit log with a SHA-256 hash chain (tamper-evident).
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuditRecord {
    pub ts_unix_ms: u128,
    pub user: String,
    pub device_id: String,
    pub device_path: String,
    pub operation: String,
    pub method: String,
    pub mode: String,
    pub result: String,
    pub details: serde_json::Value,
    pub prev_hash: String,
    pub hash: String,
}

#[derive(Debug, thiserror::Error)]
pub enum AuditError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("chain broken at line {0}")]
    ChainBroken(usize),
}

pub struct AuditLog {
    path: PathBuf,
    last_hash: String,
}

const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn compute_hash(r: &AuditRecord) -> String {
    let mut c = r.clone();
    c.hash = String::new();
    let mut h = Sha256::new();
    h.update(serde_json::to_vec(&c).expect("serialisable"));
    hex::encode(h.finalize())
}

pub struct NewEntry<'a> {
    pub device_id: &'a str,
    pub device_path: &'a str,
    pub operation: &'a str,
    pub method: &'a str,
    pub mode: &'a str,
    pub result: &'a str,
    pub details: serde_json::Value,
}

impl AuditLog {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, AuditError> {
        let path = path.as_ref().to_path_buf();
        let mut last = GENESIS.to_string();
        if path.exists() {
            Self::verify(&path)?;
            for line in BufReader::new(File::open(&path)?).lines() {
                let rec: AuditRecord = serde_json::from_str(&line?)?;
                last = rec.hash;
            }
        }
        Ok(AuditLog {
            path,
            last_hash: last,
        })
    }

    pub fn append(&mut self, e: NewEntry<'_>) -> Result<AuditRecord, AuditError> {
        let mut rec = AuditRecord {
            ts_unix_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0),
            user: std::env::var("USER")
                .or_else(|_| std::env::var("USERNAME"))
                .unwrap_or_else(|_| "unknown".into()),
            device_id: e.device_id.into(),
            device_path: e.device_path.into(),
            operation: e.operation.into(),
            method: e.method.into(),
            mode: e.mode.into(),
            result: e.result.into(),
            details: e.details,
            prev_hash: self.last_hash.clone(),
            hash: String::new(),
        };
        let mut oo = OpenOptions::new();
        oo.create(true).read(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            oo.mode(0o600); // the log is evidence: only its owner (the helper / root) reads it
        }
        let mut f = oo.open(&self.path)?;
        // Several processes (two helpers, helper + CLI) may share this file: serialise the writers and
        // chain onto the hash that is really last in the file, not on what this process remembers.
        lock_exclusive(&f)?;
        let on_disk = last_hash_in(&mut f)?;
        rec.prev_hash = on_disk.unwrap_or_else(|| GENESIS.to_string());
        rec.hash = compute_hash(&rec);
        writeln!(f, "{}", serde_json::to_string(&rec)?)?;
        f.sync_all()?;
        self.last_hash = rec.hash.clone();
        Ok(rec)
    }

    /// Re-checks the whole chain; returns the number of records.
    pub fn verify(path: &Path) -> Result<usize, AuditError> {
        let mut prev = GENESIS.to_string();
        let mut n = 0;
        for (i, line) in BufReader::new(File::open(path)?).lines().enumerate() {
            let rec: AuditRecord =
                serde_json::from_str(&line?).map_err(|_| AuditError::ChainBroken(i + 1))?;
            if rec.prev_hash != prev || compute_hash(&rec) != rec.hash {
                return Err(AuditError::ChainBroken(i + 1));
            }
            prev = rec.hash;
            n += 1;
        }
        Ok(n)
    }
}

#[cfg(unix)]
fn lock_exclusive(f: &File) -> std::io::Result<()> {
    use std::os::unix::io::AsRawFd;
    // blocks until the other writer is done; released when `f` is closed
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(unix))]
fn lock_exclusive(_f: &File) -> std::io::Result<()> {
    Ok(()) // best effort on Windows: the helper there is a single instance; the tail is still re-read below
}

/// Hash of the last record in the file (reads only the tail), or None for an empty file.
fn last_hash_in(f: &mut File) -> Result<Option<String>, AuditError> {
    let len = f.seek(SeekFrom::End(0))?;
    let mut window: u64 = 64 * 1024;
    loop {
        let start = len.saturating_sub(window);
        f.seek(SeekFrom::Start(start))?;
        let mut buf = Vec::new();
        f.take(len - start).read_to_end(&mut buf)?;
        let text = String::from_utf8_lossy(&buf);
        let mut lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        if start > 0 && !lines.is_empty() {
            lines.remove(0); // may be cut in the middle
        }
        if let Some(last) = lines.last() {
            let rec: AuditRecord = serde_json::from_str(last)?;
            return Ok(Some(rec.hash));
        }
        if start == 0 {
            return Ok(None);
        }
        window *= 4;
    }
}
