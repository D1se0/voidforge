//! File shredder and free-space wiper (no device involved).
use super::method::Method;
use crate::safety::{FileAuthorization, Mode};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

const BLOCK: usize = 1 << 20;

#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct ShredReport {
    pub files: u64,
    pub bytes: u64,
    pub skipped: Vec<String>,
    pub dry_run: bool,
}

fn overwrite_file(path: &Path, method: &Method) -> io::Result<u64> {
    let len = fs::metadata(path)?.len();
    let mut f = OpenOptions::new().write(true).open(path)?;
    let mut buf = vec![0u8; BLOCK];
    for spec in method.passes() {
        let mut off = 0u64;
        while off < len {
            let n = BLOCK.min((len - off) as usize);
            spec.fill(off, &mut buf[..n]);
            unix_or_win_impl::write_at(&f, &buf[..n], off)?;
            off += n as u64;
        }
        f.flush()?;
        f.sync_all()?;
    }
    f.set_len(0)?;
    f.sync_all()?;
    Ok(len)
}

#[cfg(unix)]
mod unix_or_win_impl {
    pub fn write_at(f: &std::fs::File, b: &[u8], off: u64) -> std::io::Result<()> {
        std::os::unix::fs::FileExt::write_all_at(f, b, off)
    }
}
#[cfg(windows)]
mod unix_or_win_impl {
    pub fn write_at(f: &std::fs::File, b: &[u8], mut off: u64) -> std::io::Result<()> {
        let mut b = b;
        while !b.is_empty() {
            let n = std::os::windows::fs::FileExt::seek_write(f, b, off)?;
            b = &b[n..];
            off += n as u64;
        }
        Ok(())
    }
}

fn random_name(dir: &Path) -> std::path::PathBuf {
    let mut r = [0u8; 8];
    getrandom::fill(&mut r).expect("randomness");
    dir.join(hex::encode(r))
}

/// Overwrites then renames and deletes `path` (file or directory tree). Symlinks are removed, never followed.
pub fn shred_path(
    auth: &FileAuthorization,
    method: &Method,
    report: &mut ShredReport,
) -> io::Result<()> {
    report.dry_run = auth.mode != Mode::Real;
    shred_rec(Path::new(&auth.path), method, report)
}

fn shred_rec(path: &Path, method: &Method, rep: &mut ShredReport) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        rep.skipped.push(format!(
            "{} (symlink: link removed, target untouched)",
            path.display()
        ));
        if !rep.dry_run {
            fs::remove_file(path)?;
        }
    } else if meta.is_dir() {
        for e in fs::read_dir(path)? {
            shred_rec(&e?.path(), method, rep)?;
        }
        if !rep.dry_run {
            fs::remove_dir(path)?;
        }
    } else if meta.is_file() {
        rep.files += 1;
        rep.bytes += meta.len();
        if !rep.dry_run {
            overwrite_file(path, method)?;
            let new = random_name(path.parent().unwrap_or(Path::new(".")));
            fs::rename(path, &new)?;
            fs::remove_file(&new)?;
        }
    } else {
        rep.skipped
            .push(format!("{} (special file)", path.display()));
    }
    Ok(())
}

/// Fills all free space under `dir` with each pass of `method`, then deletes the filler files.
/// Existing data is untouched. When a large write hits ENOSPC the write size is halved down to
/// 4 KiB, so the last scattered free blocks are overwritten too. Returns bytes written (all passes).
pub fn wipe_free_space(
    auth: &FileAuthorization,
    method: &Method,
    progress: &mut dyn FnMut(u64),
) -> io::Result<u64> {
    if auth.mode != Mode::Real {
        return Ok(0);
    }
    const MIN_CHUNK: usize = 4096;
    let dir = Path::new(&auth.path);
    let mut total = 0u64;
    let mut buf = vec![0u8; BLOCK];
    for spec in method.passes() {
        let mut files = vec![];
        let mut idx = 0u64;
        let mut chunk = BLOCK;
        'fill: loop {
            let p = dir.join(format!(".voidforge-fill-{idx}"));
            idx += 1;
            let mut f = match OpenOptions::new().write(true).create_new(true).open(&p) {
                Ok(f) => f,
                Err(e) if is_full(&e) => {
                    if chunk > MIN_CHUNK {
                        chunk /= 2;
                        continue;
                    }
                    break;
                }
                Err(e) => return cleanup_err(files, e),
            };
            files.push(p);
            let mut off = 0u64;
            while off < (1 << 30) {
                spec.fill(off, &mut buf[..chunk]);
                match f.write(&buf[..chunk]) {
                    Ok(n) => {
                        off += n as u64;
                        total += n as u64;
                        progress(total);
                    }
                    Err(e) if is_full(&e) => {
                        if chunk > MIN_CHUNK {
                            chunk /= 2;
                        } else {
                            let _ = f.sync_all();
                            break 'fill;
                        }
                    }
                    Err(e) => return cleanup_err(files, e),
                }
            }
            f.sync_all()?;
        }
        for p in files {
            let _ = fs::remove_file(p);
        }
    }
    Ok(total)
}

fn is_full(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::StorageFull
        || e.raw_os_error() == Some(28)
        || e.raw_os_error() == Some(112)
}

fn cleanup_err(files: Vec<std::path::PathBuf>, e: io::Error) -> io::Result<u64> {
    for p in files {
        let _ = fs::remove_file(p);
    }
    Err(e)
}
