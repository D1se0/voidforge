//! Sector-by-sector clone of a source into an image file, with SHA-256 and bad-sector tolerance.
use super::source::ReadOnlySource;
use super::RecoverError;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Serialize)]
pub struct ImageReport {
    pub bytes: u64,
    pub sha256: String,
    /// Unreadable regions (offset, len): zero-filled in the image.
    pub bad_ranges: Vec<(u64, u64)>,
}

pub fn create_image(
    src: &dyn ReadOnlySource,
    dest: &Path,
    block: usize,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<ImageReport, RecoverError> {
    let mut out = std::io::BufWriter::new(
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest)?,
    );
    let size = src.size();
    let mut h = Sha256::new();
    let mut buf = vec![0u8; block.max(512)];
    let mut bad: Vec<(u64, u64)> = vec![];
    let mut off = 0u64;
    while off < size {
        if cancel.load(Ordering::Relaxed) {
            return Err(RecoverError::Cancelled);
        }
        let n = buf.len().min((size - off) as usize);
        match src.read_exact_at(off, &mut buf[..n]) {
            Ok(()) => {}
            Err(_) => {
                // Retry sector by sector to isolate the bad ones.
                for s in (0..n).step_by(512) {
                    let e = (s + 512).min(n);
                    if src.read_exact_at(off + s as u64, &mut buf[s..e]).is_err() {
                        buf[s..e].fill(0);
                        match bad.last_mut() {
                            Some(l) if l.0 + l.1 == off + s as u64 => l.1 += (e - s) as u64,
                            _ => bad.push((off + s as u64, (e - s) as u64)),
                        }
                    }
                }
            }
        }
        out.write_all(&buf[..n])?;
        h.update(&buf[..n]);
        off += n as u64;
        progress(off, size);
    }
    out.flush()?;
    out.get_ref().sync_all()?;
    Ok(ImageReport {
        bytes: size,
        sha256: hex::encode(h.finalize()),
        bad_ranges: bad,
    })
}

/// SHA-256 of a whole source (used to prove the source did not change).
pub fn hash_source(src: &dyn ReadOnlySource) -> Result<String, RecoverError> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 4 << 20];
    let mut off = 0;
    while off < src.size() {
        let n = buf.len().min((src.size() - off) as usize);
        src.read_exact_at(off, &mut buf[..n])?;
        h.update(&buf[..n]);
        off += n as u64;
    }
    Ok(hex::encode(h.finalize()))
}
