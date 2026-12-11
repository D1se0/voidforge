//! Block targets: real files/devices (optionally direct I/O), memory, and fault injection for tests.
use std::alloc::{alloc_zeroed, dealloc, Layout};
use std::fs::{File, OpenOptions};
use std::io;
use std::ops::{Deref, DerefMut};
use std::path::Path;

pub const ALIGN: usize = 4096;

/// Heap buffer aligned to 4096 (required by O_DIRECT / FILE_FLAG_NO_BUFFERING).
pub struct AlignedBuf {
    ptr: *mut u8,
    len: usize,
}

impl AlignedBuf {
    pub fn new(len: usize) -> Self {
        let len = len.max(ALIGN).div_ceil(ALIGN) * ALIGN;
        let layout = Layout::from_size_align(len, ALIGN).expect("valid layout");
        // SAFETY: layout has non-zero size.
        let ptr = unsafe { alloc_zeroed(layout) };
        assert!(!ptr.is_null(), "allocation failed");
        AlignedBuf { ptr, len }
    }
}
impl Drop for AlignedBuf {
    fn drop(&mut self) {
        // SAFETY: same layout as allocation.
        unsafe {
            dealloc(
                self.ptr,
                Layout::from_size_align(self.len, ALIGN).expect("valid layout"),
            )
        }
    }
}
impl Deref for AlignedBuf {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        // SAFETY: ptr valid for len bytes for the lifetime of self.
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
}
impl DerefMut for AlignedBuf {
    fn deref_mut(&mut self) -> &mut [u8] {
        // SAFETY: unique access through &mut self.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}
// SAFETY: owns its allocation exclusively.
unsafe impl Send for AlignedBuf {}

pub trait Target {
    fn size(&self) -> u64;
    fn write_at(&mut self, offset: u64, data: &[u8]) -> io::Result<()>;
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()>;
    fn flush(&mut self) -> io::Result<()>;
    /// Alignment granularity for I/O (1 when unrestricted).
    fn granularity(&self) -> u64 {
        1
    }
    fn is_direct(&self) -> bool {
        false
    }
}

#[cfg(unix)]
fn pwrite(f: &File, buf: &[u8], off: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::write_at(f, buf, off)
}
#[cfg(unix)]
fn pread(f: &File, buf: &mut [u8], off: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(f, buf, off)
}
#[cfg(windows)]
fn pwrite(f: &File, buf: &[u8], off: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_write(f, buf, off)
}
#[cfg(windows)]
fn pread(f: &File, buf: &mut [u8], off: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(f, buf, off)
}

pub struct FileTarget {
    direct: Option<File>,
    buffered: File,
    size: u64,
    sector: u64,
    bounce: AlignedBuf,
}

impl FileTarget {
    /// `size_hint`: required for raw Windows drives (seek-to-end does not work there).
    pub fn open(path: &Path, direct: bool, size_hint: Option<u64>) -> io::Result<Self> {
        let buffered = OpenOptions::new().read(true).write(true).open(path)?;
        let size = match size_hint {
            Some(s) => s,
            None => {
                let m = buffered.metadata()?;
                if m.is_file() {
                    m.len()
                } else {
                    use std::io::{Seek, SeekFrom};
                    (&buffered).seek(SeekFrom::End(0))?
                }
            }
        };
        let direct_file = if direct {
            let mut o = OpenOptions::new();
            o.read(true).write(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::custom_flags(&mut o, libc::O_DIRECT | libc::O_DSYNC);
            #[cfg(windows)]
            std::os::windows::fs::OpenOptionsExt::custom_flags(&mut o, 0x2000_0000 | 0x8000_0000); // NO_BUFFERING | WRITE_THROUGH
            o.open(path).ok() // filesystems without O_DIRECT (tmpfs) fall back to buffered
        } else {
            None
        };
        Ok(FileTarget {
            direct: direct_file,
            buffered,
            size,
            sector: 4096,
            bounce: AlignedBuf::new(ALIGN * 256),
        })
    }

    fn aligned(&self, off: u64, len: usize) -> bool {
        off.is_multiple_of(self.sector)
            && (len as u64).is_multiple_of(self.sector)
            && off + len as u64 <= self.size
    }
}

fn write_all(f: &File, mut data: &[u8], mut off: u64) -> io::Result<()> {
    while !data.is_empty() {
        let n = pwrite(f, data, off)?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::WriteZero, "write returned 0"));
        }
        data = &data[n..];
        off += n as u64;
    }
    Ok(())
}
fn read_exact(f: &File, buf: &mut [u8], mut off: u64) -> io::Result<()> {
    let mut done = 0;
    while done < buf.len() {
        let n = pread(f, &mut buf[done..], off)?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "short read"));
        }
        done += n;
        off += n as u64;
    }
    Ok(())
}

impl Target for FileTarget {
    fn size(&self) -> u64 {
        self.size
    }
    fn granularity(&self) -> u64 {
        if self.direct.is_some() {
            self.sector
        } else {
            1
        }
    }
    fn is_direct(&self) -> bool {
        self.direct.is_some()
    }
    fn write_at(&mut self, offset: u64, data: &[u8]) -> io::Result<()> {
        if offset + data.len() as u64 > self.size {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "write past end of target",
            ));
        }
        match &self.direct {
            Some(d) if self.aligned(offset, data.len()) => {
                // O_DIRECT needs an aligned memory address as well.
                if (data.as_ptr() as usize).is_multiple_of(ALIGN) {
                    write_all(d, data, offset)
                } else {
                    for (i, chunk) in data.chunks(self.bounce.len()).enumerate() {
                        self.bounce[..chunk.len()].copy_from_slice(chunk);
                        write_all(
                            d,
                            &self.bounce[..chunk.len()],
                            offset + (i * self.bounce.len()) as u64,
                        )?;
                    }
                    Ok(())
                }
            }
            _ => write_all(&self.buffered, data, offset),
        }
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        if offset + buf.len() as u64 > self.size {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "read past end of target",
            ));
        }
        match &self.direct {
            Some(d) if self.aligned(offset, buf.len()) => {
                if (buf.as_ptr() as usize).is_multiple_of(ALIGN) {
                    read_exact(d, buf, offset)
                } else {
                    let cap = self.bounce.len();
                    for (i, chunk) in buf.chunks_mut(cap).enumerate() {
                        let n = chunk.len();
                        read_exact(d, &mut self.bounce[..n], offset + (i * cap) as u64)?;
                        chunk.copy_from_slice(&self.bounce[..n]);
                    }
                    Ok(())
                }
            }
            _ => read_exact(&self.buffered, buf, offset),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        self.buffered.sync_all()?;
        if let Some(d) = &self.direct {
            let _ = d.sync_all();
        }
        Ok(())
    }
}

/// In-memory target for unit/property tests.
pub struct MemTarget(pub Vec<u8>);

impl MemTarget {
    pub fn new(size: usize, fill: u8) -> Self {
        MemTarget(vec![fill; size])
    }
}
impl Target for MemTarget {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }
    fn write_at(&mut self, o: u64, d: &[u8]) -> io::Result<()> {
        let o = o as usize;
        if o + d.len() > self.0.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "past end"));
        }
        self.0[o..o + d.len()].copy_from_slice(d);
        Ok(())
    }
    fn read_at(&mut self, o: u64, b: &mut [u8]) -> io::Result<()> {
        let o = o as usize;
        if o + b.len() > self.0.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "past end"));
        }
        b.copy_from_slice(&self.0[o..o + b.len()]);
        Ok(())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub enum Fault {
    /// Writes overlapping [start, end) fail with EIO (bad sectors). `remaining` = how many times it fails (None = always).
    BadRange {
        start: u64,
        end: u64,
        remaining: Option<u32>,
    },
    /// After this many total bytes written, the device "disappears" (BrokenPipe).
    DisconnectAfter(u64),
    /// Reads overlapping the range return corrupted data (to test verification).
    CorruptRead { start: u64, end: u64 },
}

pub struct FaultyTarget<T: Target> {
    pub inner: T,
    pub faults: Vec<Fault>,
    pub written: u64,
}

impl<T: Target> FaultyTarget<T> {
    pub fn new(inner: T, faults: Vec<Fault>) -> Self {
        FaultyTarget {
            inner,
            faults,
            written: 0,
        }
    }
}
impl<T: Target> Target for FaultyTarget<T> {
    fn size(&self) -> u64 {
        self.inner.size()
    }
    fn write_at(&mut self, o: u64, d: &[u8]) -> io::Result<()> {
        let end = o + d.len() as u64;
        for f in self.faults.iter_mut() {
            match f {
                Fault::BadRange {
                    start,
                    end: e,
                    remaining,
                } if o < *e && end > *start => {
                    if let Some(r) = remaining {
                        if *r == 0 {
                            continue;
                        }
                        *r -= 1;
                    }
                    return Err(io::Error::other("injected I/O error")); // platform-neutral: raw errno 5 is ACCESS_DENIED (fatal) on Windows
                }
                Fault::DisconnectAfter(n) if self.written >= *n => {
                    return Err(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        "device disconnected",
                    ));
                }
                _ => {}
            }
        }
        self.written += d.len() as u64;
        self.inner.write_at(o, d)
    }
    fn read_at(&mut self, o: u64, b: &mut [u8]) -> io::Result<()> {
        self.inner.read_at(o, b)?;
        let end = o + b.len() as u64;
        for f in &self.faults {
            if let Fault::CorruptRead { start, end: e } = f {
                if o < *e && end > *start {
                    b[0] ^= 0xFF;
                }
            }
        }
        Ok(())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Size-only target for dry-runs: any actual I/O is a bug and fails loudly.
pub struct NullTarget(pub u64);
impl Target for NullTarget {
    fn size(&self) -> u64 {
        self.0
    }
    fn write_at(&mut self, _: u64, _: &[u8]) -> io::Result<()> {
        Err(io::Error::other("NullTarget: I/O attempted in dry-run"))
    }
    fn read_at(&mut self, _: u64, _: &mut [u8]) -> io::Result<()> {
        Err(io::Error::other("NullTarget: I/O attempted in dry-run"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
