//! Writes recovered files to a destination folder (never to the source) and hashes them.
use super::source::ReadOnlySource;
use super::{FoundFile, RecoverError};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Clone)]
pub struct Extracted {
    pub id: u64,
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
}

/// Keeps only a safe file name: no separators, no `..`, no control characters, never empty.
pub fn safe_name(n: &str) -> String {
    let base = n.rsplit(['/', '\\']).next().unwrap_or("");
    let s: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_start_matches('.').to_string();
    if s.is_empty() {
        "unnamed".into()
    } else {
        s.chars().take(200).collect()
    }
}

fn unique(dir: &Path, name: &str) -> PathBuf {
    let mut p = dir.join(name);
    let mut i = 1;
    while p.exists() {
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) => (s.to_string(), format!(".{e}")),
            None => (name.to_string(), String::new()),
        };
        p = dir.join(format!("{stem}_{i}{ext}"));
        i += 1;
    }
    p
}

/// Extent with `offset == u64::MAX` is a hole (sparse run): written as zeros.
pub fn extract_file(
    src: &dyn ReadOnlySource,
    f: &FoundFile,
    dest_dir: &Path,
    keep_paths: bool,
) -> Result<Extracted, RecoverError> {
    let mut dir = dest_dir.to_path_buf();
    if keep_paths && !f.path.is_empty() {
        for comp in f
            .path
            .split('/')
            .filter(|c| !c.is_empty())
            .rev()
            .skip(1)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            dir.push(safe_name(comp));
        }
        std::fs::create_dir_all(&dir)?;
    }
    let path = unique(&dir, &safe_name(&f.name));
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    let mut h = Sha256::new();
    let mut left = f.size;
    let mut write = |out: &mut std::fs::File, b: &[u8]| -> Result<(), RecoverError> {
        out.write_all(b)?;
        h.update(b);
        Ok(())
    };
    if let Some(d) = &f.inline_data {
        let n = (d.len() as u64).min(left) as usize;
        write(&mut out, &d[..n])?;
        left -= n as u64;
    }
    let mut buf = vec![0u8; 1 << 20];
    for e in &f.extents {
        let mut off = 0u64;
        while off < e.len && left > 0 {
            let n = (buf.len() as u64).min(e.len - off).min(left) as usize;
            if e.offset == u64::MAX {
                buf[..n].fill(0);
            } else {
                // unreadable/short regions come out as zeros rather than aborting the whole file
                let got = src.read_at(e.offset + off, &mut buf[..n]).unwrap_or(0);
                buf[got..n].fill(0);
            }
            write(&mut out, &buf[..n])?;
            off += n as u64;
            left -= n as u64;
        }
        if left == 0 {
            break;
        }
    }
    if left > 0 {
        // metadata promised more data than the extents cover (truncated recovery)
        let z = vec![0u8; left.min(1 << 20) as usize];
        while left > 0 {
            let n = (z.len() as u64).min(left) as usize;
            write(&mut out, &z[..n])?;
            left -= n as u64;
        }
    }
    out.sync_all()?;
    Ok(Extracted {
        id: f.id,
        path,
        size: f.size,
        sha256: hex::encode(h.finalize()),
    })
}

/// Reads at most `max` bytes of a found file's content into memory (for previews). Same extent rules as [`extract_file`].
pub fn read_prefix(src: &dyn ReadOnlySource, f: &FoundFile, max: usize) -> Vec<u8> {
    let want = (f.size as usize).min(max);
    let mut out = Vec::with_capacity(want);
    if let Some(d) = &f.inline_data {
        out.extend_from_slice(&d[..d.len().min(want)]);
    }
    for e in &f.extents {
        if out.len() >= want {
            break;
        }
        let n = (e.len as usize).min(want - out.len());
        if e.offset == u64::MAX {
            out.resize(out.len() + n, 0);
        } else {
            let mut b = vec![0u8; n];
            let got = src.read_at(e.offset, &mut b).unwrap_or(0);
            b[got..].fill(0);
            out.extend_from_slice(&b);
        }
    }
    out.resize(want.min(out.len().max(want)), 0);
    out
}
