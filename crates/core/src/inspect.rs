//! Read-only disk inspection: classifies every region of a device (zero / 0xFF / sparse / data), measures entropy,
//! hashes the whole surface and captures hex samples. Used to *prove* a wipe: a zero-wiped disk must come out 100 % zero.
//! There is intentionally no write path in this module.
use crate::recover::source::ReadOnlySource;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};

pub const MIN_CELLS: usize = 16;
pub const MAX_CELLS: usize = 8192;
const CHUNK: usize = 1 << 20;

/// Cell classes, one character each in [`InspectReport::cells`].
pub const ZERO: char = '0';
pub const ONES: char = '1';
pub const SPARSE: char = 's';
pub const DATA: char = 'd';
pub const UNREADABLE: char = '?';

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Sample {
    pub label: String,
    pub offset: u64,
    pub hex: String,
    pub ascii: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct InspectReport {
    pub total_bytes: u64,
    pub cell_bytes: u64,
    /// One class character per cell, in disk order.
    pub cells: String,
    pub zero_bytes: u64,
    pub ones_bytes: u64,
    pub other_bytes: u64,
    pub unreadable_bytes: u64,
    pub zero_percent: f64,
    /// True only when every byte of the surface was read and equals 0x00.
    pub all_zero: bool,
    /// Shannon entropy of the whole surface, bits per byte (0 = uniform, 8 = random).
    pub entropy_bits: f64,
    pub sha256: Option<String>,
    pub first_nonzero: Option<u64>,
    pub samples: Vec<Sample>,
    pub cancelled: bool,
}

fn entropy(hist: &[u64; 256], total: u64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    let t = total as f64;
    hist.iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = c as f64 / t;
            -p * p.log2()
        })
        .sum()
}

fn sample(src: &dyn ReadOnlySource, label: &str, offset: u64, len: usize) -> Option<Sample> {
    let b = src.read_vec(offset, len).ok()?;
    if b.is_empty() {
        return None;
    }
    Some(Sample {
        label: label.to_string(),
        offset,
        hex: b
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect::<Vec<_>>()
            .join(" "),
        ascii: b
            .iter()
            .map(|&x| {
                if (0x20..0x7f).contains(&x) {
                    x as char
                } else {
                    '.'
                }
            })
            .collect(),
    })
}

/// Reads the whole source once. `progress(bytes_done, total, cell_index, class)` fires after each finished cell.
pub fn inspect(
    src: &dyn ReadOnlySource,
    cells: usize,
    hash: bool,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64, usize, char),
) -> InspectReport {
    let total = src.size();
    let cells = cells.clamp(MIN_CELLS, MAX_CELLS);
    // cell size is a multiple of 4096 so raw Windows devices only ever see aligned reads
    let cell_bytes = total.div_ceil(cells as u64).div_ceil(4096).max(1) * 4096;
    let n_cells = total.div_ceil(cell_bytes) as usize;
    let mut classes = String::with_capacity(n_cells);
    let (mut read, mut other, mut unreadable) = (0u64, 0u64, 0u64);
    let mut all_hist = [0u64; 256];
    let mut hasher = hash.then(Sha256::new);
    let mut first_nonzero = None;
    let mut buf = vec![0u8; CHUNK];
    let mut done = 0u64;
    let mut cancelled = false;
    'cells: for ci in 0..n_cells {
        let start = ci as u64 * cell_bytes;
        let end = (start + cell_bytes).min(total);
        let mut hist = [0u64; 256];
        let mut bad = false;
        let mut pos = start;
        while pos < end {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break 'cells;
            }
            let want = (CHUNK as u64).min(end - pos) as usize;
            match src.read_at(pos, &mut buf[..want]) {
                Ok(n) if n > 0 => {
                    let b = &buf[..n];
                    for &x in b {
                        hist[x as usize] += 1;
                    }
                    if first_nonzero.is_none() {
                        if let Some(i) = b.iter().position(|&x| x != 0) {
                            first_nonzero = Some(pos + i as u64);
                        }
                    }
                    if let Some(h) = hasher.as_mut() {
                        h.update(b);
                    }
                    pos += n as u64;
                }
                _ => {
                    // unreadable region: counted, never reported as zero
                    bad = true;
                    unreadable += end - pos;
                    break;
                }
            }
        }
        let len = if bad { 0 } else { end - start };
        let class = if bad {
            UNREADABLE
        } else if hist[0] == len {
            ZERO
        } else if hist[255] == len {
            ONES
        } else {
            other += len;
            if entropy(&hist, len) >= 6.5 {
                DATA
            } else {
                SPARSE
            }
        };
        if !bad {
            read += len;
            for (a, h) in all_hist.iter_mut().zip(hist.iter()) {
                *a += h;
            }
        }
        classes.push(class);
        done = end;
        progress(done, total, ci, class);
    }
    let samples = if cancelled {
        vec![]
    } else {
        let mut v = vec![];
        v.extend(sample(src, "Sector 0 (inicio)", 0, 256));
        if total > 1 << 20 {
            v.extend(sample(src, "Centro del disco", (total / 2) & !511, 256));
        }
        if total > 512 {
            v.extend(sample(src, "Último sector", (total - 512) & !511, 256));
        }
        if let Some(o) = first_nonzero {
            v.extend(sample(src, "Primer byte distinto de cero", o & !15, 128));
        }
        v
    };
    InspectReport {
        total_bytes: total,
        cell_bytes,
        cells: classes,
        zero_bytes: all_hist[0],
        ones_bytes: all_hist[255],
        other_bytes: other,
        unreadable_bytes: unreadable,
        zero_percent: if total == 0 {
            0.0
        } else {
            all_hist[0] as f64 * 100.0 / total as f64
        },
        all_zero: !cancelled
            && unreadable == 0
            && total > 0
            && all_hist[0] == total
            && read == total,
        entropy_bits: entropy(&all_hist, read.min(done)),
        sha256: hasher
            .filter(|_| !cancelled && unreadable == 0)
            .map(|h| hex::encode(h.finalize())),
        first_nonzero,
        samples,
        cancelled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Mem(Vec<u8>);
    impl ReadOnlySource for Mem {
        fn size(&self) -> u64 {
            self.0.len() as u64
        }
        fn read_at(&self, o: u64, b: &mut [u8]) -> std::io::Result<usize> {
            let o = o as usize;
            if o >= self.0.len() {
                return Ok(0);
            }
            let n = b.len().min(self.0.len() - o);
            b[..n].copy_from_slice(&self.0[o..o + n]);
            Ok(n)
        }
    }
    fn run(d: Vec<u8>, cells: usize) -> InspectReport {
        inspect(
            &Mem(d),
            cells,
            true,
            &AtomicBool::new(false),
            &mut |_, _, _, _| {},
        )
    }

    #[test]
    fn zeroed_disk_is_proven_all_zero() {
        let r = run(vec![0; 3 << 20], 32);
        assert!(r.all_zero && r.zero_percent == 100.0 && r.first_nonzero.is_none());
        assert!(r.cells.chars().all(|c| c == ZERO));
        assert_eq!(
            r.sha256.as_deref(),
            Some(hex::encode(Sha256::digest(vec![0u8; 3 << 20])).as_str())
        );
    }

    #[test]
    fn single_stray_byte_breaks_the_proof_and_is_located() {
        let mut d = vec![0u8; 3 << 20];
        d[2_000_000] = 7;
        let r = run(d, 64);
        assert!(!r.all_zero);
        assert_eq!(r.first_nonzero, Some(2_000_000));
        assert_eq!(r.cells.chars().filter(|&c| c != ZERO).count(), 1);
        assert!(r.samples.iter().any(|s| s.label.starts_with("Primer byte")));
    }

    #[test]
    fn classifies_ones_random_and_sparse() {
        let mut d = vec![0u8; 4 << 20];
        d[..(1 << 20)].fill(0xFF);
        let mut x = 0x1234_5678_9abc_def0u64;
        for b in &mut d[(1 << 20)..(2 << 20)] {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            *b = (x >> 24) as u8;
        }
        for i in ((2 << 20)..(3 << 20)).step_by(4096) {
            d[i] = 1;
        }
        let r = run(d, 16);
        let c: Vec<char> = r.cells.chars().collect();
        assert_eq!(c[0], ONES);
        assert_eq!(c[5], DATA);
        assert_eq!(c[9], SPARSE);
        assert_eq!(c[15], ZERO);
        assert!(r.entropy_bits > 1.0);
    }

    #[test]
    fn cancel_is_reported_and_no_hash_is_claimed() {
        let c = AtomicBool::new(true);
        let r = inspect(&Mem(vec![0; 1 << 20]), 16, true, &c, &mut |_, _, _, _| {});
        assert!(r.cancelled && !r.all_zero && r.sha256.is_none());
    }
}
