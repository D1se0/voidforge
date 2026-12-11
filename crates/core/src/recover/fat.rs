//! FAT12/16/32 and exFAT quick recovery: walks directories, reports deleted entries.
use super::source::ReadOnlySource;
use super::{Extent, FoundFile, Origin, RecoverError};

fn u16le(b: &[u8], o: usize) -> u64 {
    u16::from_le_bytes([b[o], b[o + 1]]) as u64
}
fn u32le(b: &[u8], o: usize) -> u64 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as u64
}

fn dos_time(d: u64, t: u64) -> Option<i64> {
    let (y, mo, da) = (
        1980 + (d >> 9) as i64,
        ((d >> 5) & 15) as i64,
        (d & 31) as i64,
    );
    if !(1..=12).contains(&mo) || da == 0 {
        return None;
    }
    // days from civil
    let (yy, m) = if mo <= 2 {
        (y - 1, mo + 9)
    } else {
        (y, mo - 3)
    };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * m + 2) / 5 + da - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + ((t >> 11) * 3600 + ((t >> 5) & 63) * 60 + (t & 31) * 2) as i64)
}

struct Vol<'a> {
    src: &'a dyn ReadOnlySource,
    cluster: u64,
    data_off: u64,
    fat: Vec<u8>,
    fat_kind: u8, // 12, 16, 32
    root_fixed: Option<(u64, u64)>,
    root_cluster: u64,
    clusters: u64,
}

impl Vol<'_> {
    fn next(&self, c: u64) -> u64 {
        let f = &self.fat;
        match self.fat_kind {
            32 => f
                .get(c as usize * 4..c as usize * 4 + 4)
                .map_or(0x0FFF_FFFF, |b| {
                    u32::from_le_bytes(b.try_into().unwrap()) as u64 & 0x0FFF_FFFF
                }),
            16 => f
                .get(c as usize * 2..c as usize * 2 + 2)
                .map_or(0xFFFF, |b| u16::from_le_bytes([b[0], b[1]]) as u64),
            _ => {
                let o = (c + c / 2) as usize;
                f.get(o..o + 2).map_or(0xFFF, |b| {
                    let v = u16::from_le_bytes([b[0], b[1]]) as u64;
                    if c & 1 == 1 {
                        v >> 4
                    } else {
                        v & 0xFFF
                    }
                })
            }
        }
    }
    fn is_eoc(&self, v: u64) -> bool {
        v >= match self.fat_kind {
            32 => 0x0FFF_FFF8,
            16 => 0xFFF8,
            _ => 0xFF8,
        }
    }
    fn coff(&self, c: u64) -> u64 {
        self.data_off + (c - 2) * self.cluster
    }
    /// Cluster chain as extents (merged when contiguous), following the FAT, up to `size` bytes.
    fn chain(&self, first: u64, size: u64) -> Vec<Extent> {
        let (mut out, mut c, mut left): (Vec<Extent>, u64, u64) = (vec![], first, size);
        let mut guard = 0;
        while c >= 2 && c < self.clusters + 2 && left > 0 && guard < 50_000_000 {
            let n = left.min(self.cluster);
            let o = self.coff(c);
            match out.last_mut() {
                Some(l) if l.offset + l.len == o => l.len += n,
                _ => out.push(Extent { offset: o, len: n }),
            }
            left -= n;
            let nx = self.next(c);
            if self.is_eoc(nx) || nx == 0 {
                break;
            }
            c = nx;
            guard += 1;
        }
        out
    }
    /// Deleted file: the FAT chain was zeroed, so assume contiguous clusters from the first one.
    fn contiguous(&self, first: u64, size: u64) -> Vec<Extent> {
        if first < 2 || first >= self.clusters + 2 {
            return vec![];
        }
        vec![Extent {
            offset: self.coff(first),
            len: size.min((self.clusters + 2 - first) * self.cluster),
        }]
    }
}

pub fn scan(src: &dyn ReadOnlySource, only_deleted: bool) -> Result<Vec<FoundFile>, RecoverError> {
    let b = src.read_vec(0, 512)?;
    if b.len() < 512 || b[510] != 0x55 || b[511] != 0xAA {
        return Err(RecoverError::Fs("no boot sector".into()));
    }
    if &b[3..11] == b"EXFAT   " {
        return scan_exfat(src, &b, only_deleted);
    }
    let bps = u16le(&b, 0x0B);
    let spc = b[0x0D] as u64;
    let (rsv, nfats) = (u16le(&b, 0x0E), b[0x10] as u64);
    let root_ent = u16le(&b, 0x11);
    let total = if u16le(&b, 0x13) != 0 {
        u16le(&b, 0x13)
    } else {
        u32le(&b, 0x20)
    };
    let fatsz = if u16le(&b, 0x16) != 0 {
        u16le(&b, 0x16)
    } else {
        u32le(&b, 0x24)
    };
    if bps < 512 || spc == 0 || nfats == 0 || fatsz == 0 {
        return Err(RecoverError::Fs("bad FAT geometry".into()));
    }
    let root_sectors = (root_ent * 32).div_ceil(bps);
    let data_sector = rsv + nfats * fatsz + root_sectors;
    let clusters = total.saturating_sub(data_sector) / spc;
    let kind = if root_ent == 0 {
        32
    } else if clusters < 4085 {
        12
    } else {
        16
    };
    let fat = src.read_vec(rsv * bps, (fatsz * bps) as usize)?;
    let v = Vol {
        src,
        cluster: spc * bps,
        data_off: data_sector * bps,
        fat,
        fat_kind: kind,
        root_fixed: (kind != 32).then_some(((rsv + nfats * fatsz) * bps, root_sectors * bps)),
        root_cluster: if kind == 32 { u32le(&b, 0x2C) } else { 0 },
        clusters,
    };
    let mut out = vec![];
    let root = match v.root_fixed {
        Some((o, l)) => v.src.read_vec(o, l as usize)?,
        None => read_chain(&v, v.root_cluster)?,
    };
    walk(&v, &root, "", 0, only_deleted, &mut out);
    Ok(out)
}

fn read_chain(v: &Vol, first: u64) -> Result<Vec<u8>, RecoverError> {
    let mut data = vec![];
    for e in v.chain(first, u64::MAX / 2).iter().take(4096) {
        let n = e.len.min(64 << 20) as usize;
        data.extend(v.src.read_vec(e.offset, n)?);
        if data.len() > 64 << 20 {
            break;
        }
    }
    Ok(data)
}

fn walk(v: &Vol, dir: &[u8], path: &str, depth: u32, only_deleted: bool, out: &mut Vec<FoundFile>) {
    if depth > 24 {
        return;
    }
    let mut lfn: Vec<(u8, String)> = vec![];
    for e in dir.as_chunks::<32>().0 {
        if e[0] == 0 {
            break;
        }
        let attr = e[11];
        if attr == 0x0F {
            let mut u: Vec<u16> = vec![];
            for r in [1..11, 14..26, 28..32] {
                for p in e[r].chunks(2) {
                    u.push(u16::from_le_bytes([p[0], p[1]]));
                }
            }
            let s: String = String::from_utf16_lossy(
                &u.into_iter()
                    .take_while(|&c| c != 0 && c != 0xFFFF)
                    .collect::<Vec<_>>(),
            );
            lfn.push((e[0] & 0x3F, s));
            continue;
        }
        let deleted = e[0] == 0xE5;
        let mut name = if !lfn.is_empty() {
            lfn.sort_by_key(|x| x.0);
            lfn.iter().map(|x| x.1.as_str()).collect::<String>()
        } else {
            let mut base: Vec<u8> = e[0..8].to_vec();
            if deleted {
                base[0] = b'_';
            }
            let b = String::from_utf8_lossy(&base).trim_end().to_string();
            let x = String::from_utf8_lossy(&e[8..11]).trim_end().to_string();
            if x.is_empty() {
                b
            } else {
                format!("{b}.{x}")
            }
        };
        lfn.clear();
        if attr & 0x08 != 0 || e[0] == b'.' && (e[1] == b'.' || e[1] == b' ') {
            continue;
        }
        if name.is_empty() {
            name = "unnamed".into();
        }
        let first = (u16le(e, 20) << 16) | u16le(e, 26);
        let size = u32le(e, 28);
        let full = format!("{path}/{name}");
        if attr & 0x10 != 0 {
            if first >= 2 && first < v.clusters + 2 && (!deleted || true) {
                if let Ok(d) = read_chain(v, first) {
                    if deleted && d.len() < 64 {
                        continue;
                    }
                    walk(v, &d, &full, depth + 1, only_deleted, out);
                }
            }
            continue;
        }
        if only_deleted && !deleted {
            continue;
        }
        let extents = if deleted {
            v.contiguous(first, size)
        } else {
            v.chain(first, size)
        };
        let covered: u64 = extents.iter().map(|x| x.len).sum();
        let mut q: i32 = if deleted { 80 } else { 100 };
        if covered < size {
            q = 10;
        }
        if size > v.cluster && deleted {
            q -= 20; // chain lost: contiguity is only a guess
        }
        out.push(FoundFile {
            id: 0,
            origin: Origin::Fat,
            name: name.clone(),
            path: full,
            kind: name
                .rsplit_once('.')
                .map(|x| x.1.to_lowercase())
                .unwrap_or_default(),
            size,
            modified_unix: dos_time(u16le(e, 24), u16le(e, 22)),
            deleted,
            extents,
            inline_data: if size == 0 { Some(vec![]) } else { None },
            quality: q.clamp(0, 100) as u8,
            note: if deleted && size > v.cluster {
                "FAT chain erased: assumed contiguous".into()
            } else {
                String::new()
            },
        });
    }
}

fn scan_exfat(
    src: &dyn ReadOnlySource,
    b: &[u8],
    only_deleted: bool,
) -> Result<Vec<FoundFile>, RecoverError> {
    let (ss, cs) = (1u64 << b[0x6C], 1u64 << (b[0x6C] + b[0x6D]));
    let (fat_off, clus_off, ccount, root) = (
        u32le(b, 0x50) * ss,
        u32le(b, 0x58) * ss,
        u32le(b, 0x5C),
        u32le(b, 0x60),
    );
    let fat = src.read_vec(fat_off, ((ccount + 2) * 4) as usize)?;
    let next = |c: u64| {
        fat.get(c as usize * 4..c as usize * 4 + 4)
            .map_or(0xFFFF_FFFF, |x| {
                u32::from_le_bytes(x.try_into().unwrap()) as u64
            })
    };
    let coff = |c: u64| clus_off + (c - 2) * cs;
    let mut out = vec![];
    let mut stack: Vec<(u64, String, bool, u64)> = vec![(root, String::new(), false, u64::MAX)];
    let mut visited = 0;
    while let Some((first, path, nofat, dsize)) = stack.pop() {
        visited += 1;
        if visited > 100_000 || first < 2 || first >= ccount + 2 {
            continue;
        }
        let mut data = vec![];
        if nofat {
            data = src
                .read_vec(coff(first), dsize.min(32 << 20) as usize)
                .unwrap_or_default();
        } else {
            let mut c = first;
            while c >= 2 && c < ccount + 2 && data.len() < 32 << 20 {
                data.extend(src.read_vec(coff(c), cs as usize).unwrap_or_default());
                let n = next(c);
                if !(2..0xFFFF_FFF7).contains(&n) {
                    break;
                }
                c = n;
            }
        }
        let mut i = 0;
        while i + 32 <= data.len() {
            let t = data[i];
            if t == 0 {
                break;
            }
            // 0x85 = in-use file, 0x05 = deleted file: primary entry followed by stream (0xC0/0x40) + names (0xC1/0x41)
            if t == 0x85 || t == 0x05 {
                let secs = data[i + 1] as usize;
                let deleted = t == 0x05;
                let attr = u16le(&data, i + 4);
                let mt = u32le(&data, i + 12);
                let (mut size, mut fc, mut nf, mut name_u16) = (0u64, 0u64, false, vec![]);
                for k in 1..=secs {
                    let o = i + k * 32;
                    if o + 32 > data.len() {
                        break;
                    }
                    match data[o] & 0x7F {
                        0x40 => {
                            nf = data[o + 1] & 2 != 0;
                            size = u64::from_le_bytes(data[o + 24..o + 32].try_into().unwrap());
                            fc = u32le(&data, o + 20);
                        }
                        0x41 => {
                            for p in data[o + 2..o + 32].chunks(2) {
                                name_u16.push(u16::from_le_bytes([p[0], p[1]]));
                            }
                        }
                        _ => {}
                    }
                }
                let nlen = data.get(i + 32 + 3).copied().unwrap_or(0) as usize;
                name_u16.truncate(nlen);
                let name = String::from_utf16_lossy(&name_u16);
                let full = format!("{path}/{name}");
                if attr & 0x10 != 0 {
                    // deleted directories still hold their (deleted) children in the first cluster(s)
                    stack.push((fc, full, nf, size));
                } else if !(only_deleted && !deleted) {
                    let extents = if nf || deleted {
                        vec![Extent {
                            offset: coff(fc.max(2)),
                            len: size,
                        }]
                    } else {
                        let (mut v, mut c, mut left): (Vec<Extent>, u64, u64) = (vec![], fc, size);
                        while c >= 2 && c < ccount + 2 && left > 0 {
                            let n = left.min(cs);
                            match v.last_mut() {
                                Some(l) if l.offset + l.len == coff(c) => l.len += n,
                                _ => v.push(Extent {
                                    offset: coff(c),
                                    len: n,
                                }),
                            }
                            left -= n;
                            let nx = next(c);
                            if !(2..0xFFFF_FFF7).contains(&nx) {
                                break;
                            }
                            c = nx;
                        }
                        v
                    };
                    out.push(FoundFile {
                        id: 0,
                        origin: Origin::Exfat,
                        name: name.clone(),
                        path: full,
                        kind: name
                            .rsplit_once('.')
                            .map(|x| x.1.to_lowercase())
                            .unwrap_or_default(),
                        size,
                        modified_unix: dos_time(mt >> 16, mt & 0xFFFF),
                        deleted,
                        extents,
                        inline_data: None,
                        quality: if !deleted {
                            100
                        } else if nf || size <= cs {
                            85
                        } else {
                            60
                        },
                        note: String::new(),
                    });
                }
                i += (secs + 1) * 32;
            } else {
                i += 32;
            }
        }
    }
    Ok(out)
}
