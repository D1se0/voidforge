//! Read-only data source and the guard that keeps recovered files off the source device.
use super::RecoverError;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The only way recovery code touches the disk. There is intentionally NO write method.
pub trait ReadOnlySource {
    fn size(&self) -> u64;
    /// Reads up to `buf.len()` bytes at `offset`; returns the count (0 at/after EOF).
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize>;

    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        let mut done = 0;
        while done < buf.len() {
            let n = self.read_at(offset + done as u64, &mut buf[done..])?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "short read"));
            }
            done += n;
        }
        Ok(())
    }

    /// Convenience: reads `len` bytes (fewer at EOF).
    fn read_vec(&self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let len = len.min(self.size().saturating_sub(offset) as usize);
        let mut v = vec![0u8; len];
        self.read_exact_at(offset, &mut v)?;
        Ok(v)
    }
}

pub struct FileSource {
    file: File,
    size: u64,
    pub path: PathBuf,
    reads: AtomicU64,
    /// Raw Windows devices only accept sector-multiple offsets/lengths: reads are widened to this.
    sector: u64,
}

impl FileSource {
    /// Opens strictly read-only (`O_RDONLY`).
    pub fn open(path: &Path, size_hint: Option<u64>) -> io::Result<Self> {
        let file = std::fs::OpenOptions::new().read(true).open(path)?;
        let size = match size_hint {
            Some(s) => s,
            None => {
                let m = file.metadata()?;
                if m.is_file() {
                    m.len()
                } else {
                    use std::io::{Seek, SeekFrom};
                    (&file).seek(SeekFrom::End(0))?
                }
            }
        };
        let raw = cfg!(windows) && path.to_string_lossy().starts_with(r"\\.\");
        Ok(FileSource {
            file,
            size,
            path: path.to_path_buf(),
            reads: AtomicU64::new(0),
            sector: if raw { 4096 } else { 0 },
        })
    }
    pub fn bytes_read(&self) -> u64 {
        self.reads.load(Ordering::Relaxed)
    }
}

impl ReadOnlySource for FileSource {
    fn size(&self) -> u64 {
        self.size
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        if offset >= self.size {
            return Ok(0);
        }
        let want = buf.len().min((self.size - offset) as usize);
        if self.sector > 0 {
            let sec = self.sector;
            let start = offset / sec * sec;
            let end = (offset + want as u64).div_ceil(sec) * sec;
            let mut tmp = vec![0u8; (end - start) as usize];
            let n = self.raw_read(&mut tmp, start)?;
            let skip = (offset - start) as usize;
            if n <= skip {
                return Ok(0);
            }
            let got = (n - skip).min(want);
            buf[..got].copy_from_slice(&tmp[skip..skip + got]);
            self.reads.fetch_add(got as u64, Ordering::Relaxed);
            return Ok(got);
        }
        let n = self.raw_read(&mut buf[..want], offset)?;
        self.reads.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

impl FileSource {
    fn raw_read(&self, buf: &mut [u8], offset: u64) -> io::Result<usize> {
        #[cfg(unix)]
        return std::os::unix::fs::FileExt::read_at(&self.file, buf, offset);
        #[cfg(windows)]
        return std::os::windows::fs::FileExt::seek_read(&self.file, buf, offset);
    }
}

/// A byte window of another source (a partition inside a disk image).
pub struct SubSource<'a> {
    pub inner: &'a dyn ReadOnlySource,
    pub base: u64,
    pub len: u64,
}

impl ReadOnlySource for SubSource<'_> {
    fn size(&self) -> u64 {
        self.len
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        if offset >= self.len {
            return Ok(0);
        }
        let want = buf.len().min((self.len - offset) as usize);
        self.inner.read_at(self.base + offset, &mut buf[..want])
    }
}

pub struct MemSource(pub Vec<u8>);
impl ReadOnlySource for MemSource {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let o = offset as usize;
        if o >= self.0.len() {
            return Ok(0);
        }
        let n = buf.len().min(self.0.len() - o);
        buf[..n].copy_from_slice(&self.0[o..o + n]);
        Ok(n)
    }
}

/// Refuses a destination that lives on the source device (or inside the source image).
/// `source_mounts` = mount points of every partition of the source disk (from device enumeration).
pub fn check_destination(
    source: &Path,
    dest_dir: &Path,
    source_mounts: &[String],
) -> Result<(), RecoverError> {
    let refuse = |m: String| Err(RecoverError::Refused(m));
    // The destination may not exist yet (and must not be created before this check passes):
    // resolve its deepest existing ancestor and re-attach the missing tail.
    let mut existing = dest_dir.to_path_buf();
    let mut tail: Vec<std::ffi::OsString> = vec![];
    while !existing.exists() {
        match (
            existing.file_name().map(|n| n.to_os_string()),
            existing.parent().map(|p| p.to_path_buf()),
        ) {
            (Some(n), Some(p)) => {
                tail.push(n);
                existing = if p.as_os_str().is_empty() {
                    PathBuf::from(".")
                } else {
                    p
                };
            }
            _ => break,
        }
    }
    let mut dest = existing
        .canonicalize()
        .map_err(|e| RecoverError::Io(format!("destination {}: {e}", dest_dir.display())))?;
    for t in tail.into_iter().rev() {
        dest.push(t);
    }
    // Raw devices (`\\.\PHYSICALDRIVE1`, `/dev/sdb`) cannot always be canonicalised: use them as given.
    let src = source
        .canonicalize()
        .unwrap_or_else(|_| source.to_path_buf());
    if dest == src || dest.starts_with(&src) {
        return refuse("destination is inside the source".into());
    }
    for m in source_mounts
        .iter()
        .filter(|m| !m.trim().is_empty() && !m.starts_with('['))
    {
        if let Ok(mp) = Path::new(m).canonicalize() {
            if dest.starts_with(&mp) {
                return refuse(format!(
                    "destination {} is on a filesystem of the source device (mounted at {m})",
                    dest.display()
                ));
            }
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let sm = std::fs::metadata(&src)?;
        let dm = std::fs::metadata(&existing)?;
        // Block device source: its rdev must differ from the device holding the destination.
        if sm.rdev() != 0 && sm.rdev() == dm.dev() {
            return refuse("destination is on the source device".into());
        }
    }
    Ok(())
}
