//! NTFS quick recovery: walks the $MFT, lists in-use and deleted files with paths and data runs.
use super::source::ReadOnlySource;
use super::{Extent, FoundFile, Origin, RecoverError};
use std::collections::HashMap;

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u64le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// FILETIME (100 ns since 1601) -> unix seconds.
fn ft(v: u64) -> Option<i64> {
    if v == 0 {
        return None;
    }
    Some((v / 10_000_000) as i64 - 11_644_473_600)
}

/// Applies the update-sequence fixups. False if the record is damaged.
fn fixup(rec: &mut [u8], sector: usize) -> bool {
    if rec.len() < 48 || &rec[0..4] != b"FILE" {
        return false;
    }
    let (uo, uc) = (u16le(rec, 4) as usize, u16le(rec, 6) as usize);
    if uc < 2 || uo + uc * 2 > rec.len() || uc - 1 > rec.len() / sector {
        return false;
    }
    let usn = [rec[uo], rec[uo + 1]];
    for i in 1..uc {
        let end = i * sector;
        if end > rec.len() || rec[end - 2..end] != usn {
            return false;
        }
        rec[end - 2] = rec[uo + i * 2];
        rec[end - 1] = rec[uo + i * 2 + 1];
    }
    true
}

fn parse_runs(b: &[u8], cluster: u64, real: u64) -> Vec<Extent> {
    let (mut i, mut lcn, mut out, mut left) = (0usize, 0i64, vec![], real);
    while i < b.len() && b[i] != 0 && left > 0 {
        let (ls, os) = ((b[i] & 15) as usize, (b[i] >> 4) as usize);
        i += 1;
        if ls == 0 || ls > 8 || os > 8 || i + ls + os > b.len() {
            break;
        }
        let mut len = 0u64;
        for k in 0..ls {
            len |= (b[i + k] as u64) << (8 * k);
        }
        i += ls;
        let bytes = (len * cluster).min(left);
        if os == 0 {
            out.push(Extent {
                offset: u64::MAX,
                len: bytes,
            }); // sparse hole
        } else {
            let mut d = 0i64;
            for k in 0..os {
                d |= (b[i + k] as i64) << (8 * k);
            }
            if b[i + os - 1] & 0x80 != 0 && os < 8 {
                d |= -1i64 << (8 * os);
            }
            i += os;
            lcn += d;
            if lcn < 0 {
                break;
            }
            out.push(Extent {
                offset: lcn as u64 * cluster,
                len: bytes,
            });
        }
        left -= bytes;
    }
    out
}

struct Rec {
    in_use: bool,
    dir: bool,
    parent: u64,
    name: String,
    size: u64,
    mtime: Option<i64>,
    extents: Vec<Extent>,
    inline: Option<Vec<u8>>,
    compressed: bool,
    has_data: bool,
}

fn parse_record(rec: &[u8], cluster: u64) -> Option<Rec> {
    let flags = u16le(rec, 22);
    let mut r = Rec {
        in_use: flags & 1 != 0,
        dir: flags & 2 != 0,
        parent: 0,
        name: String::new(),
        size: 0,
        mtime: None,
        extents: vec![],
        inline: None,
        compressed: false,
        has_data: false,
    };
    let mut off = u16le(rec, 20) as usize;
    let (mut best_ns, mut have_name) = (9u8, false);
    while off + 16 <= rec.len() {
        let ty = u32le(rec, off);
        if ty == 0xFFFF_FFFF {
            break;
        }
        let len = u32le(rec, off + 4) as usize;
        if len < 16 || off + len > rec.len() {
            break;
        }
        let nonres = rec[off + 8] != 0;
        let aname_len = rec[off + 9];
        match ty {
            0x10 if !nonres => {
                let c = off + u16le(rec, off + 20) as usize;
                if c + 16 <= rec.len() {
                    r.mtime = ft(u64le(rec, c + 8));
                }
            }
            0x30 if !nonres => {
                let c = off + u16le(rec, off + 20) as usize;
                if c + 66 <= rec.len() {
                    let ns = rec[c + 65];
                    // prefer Win32 (1) / Win32+DOS (3) / POSIX (0) over DOS-only (2)
                    let rank = match ns {
                        1 | 3 => 0,
                        0 => 1,
                        _ => 2,
                    };
                    if !have_name || rank < best_ns {
                        let n = rec[c + 64] as usize;
                        if c + 66 + n * 2 <= rec.len() {
                            let u: Vec<u16> = (0..n).map(|i| u16le(rec, c + 66 + i * 2)).collect();
                            r.name = String::from_utf16_lossy(&u);
                            r.parent = u64le(rec, c) & 0x0000_FFFF_FFFF_FFFF;
                            best_ns = rank;
                            have_name = true;
                        }
                    }
                }
            }
            0x80 if aname_len == 0 && !r.has_data => {
                r.has_data = true;
                if !nonres {
                    let (l, o) = (u32le(rec, off + 16) as usize, u16le(rec, off + 20) as usize);
                    if off + o + l <= rec.len() {
                        r.size = l as u64;
                        r.inline = Some(rec[off + o..off + o + l].to_vec());
                    }
                } else {
                    let (ro, real) = (u16le(rec, off + 32) as usize, u64le(rec, off + 48));
                    let comp = u16le(rec, off + 12);
                    r.compressed = comp & 0xFF != 0;
                    r.size = real;
                    if off + ro <= off + len {
                        r.extents = parse_runs(&rec[off + ro..off + len], cluster, real);
                    }
                }
            }
            _ => {}
        }
        off += len;
    }
    have_name.then_some(r)
}

pub fn scan(src: &dyn ReadOnlySource, only_deleted: bool) -> Result<Vec<FoundFile>, RecoverError> {
    let b = src.read_vec(0, 512)?;
    if b.len() < 512 || &b[3..11] != b"NTFS    " {
        return Err(RecoverError::Fs("not NTFS".into()));
    }
    let bps = u16le(&b, 0x0B) as u64;
    let cluster = bps * b[0x0D] as u64;
    let mft_lcn = u64le(&b, 0x30);
    let rs = b[0x40] as i8;
    let rec_size = if rs > 0 {
        rs as u64 * cluster
    } else {
        1u64 << (-rs)
    } as usize;
    if cluster == 0 || !(256..=65536).contains(&rec_size) {
        return Err(RecoverError::Fs("bad NTFS geometry".into()));
    }
    let mft0 = mft_lcn * cluster;
    // record 0 describes the whole $MFT (it may be fragmented)
    let mut r0 = src.read_vec(mft0, rec_size)?;
    if !fixup(&mut r0, bps as usize) {
        return Err(RecoverError::Fs("$MFT record damaged".into()));
    }
    let m = parse_record(&r0, cluster)
        .ok_or_else(|| RecoverError::Fs("$MFT has no data attribute".into()))?;
    let mut extents = m.extents.clone();
    if extents.is_empty() {
        extents.push(Extent {
            offset: mft0,
            len: m.size.max(rec_size as u64),
        });
    }
    let mut recs: HashMap<u64, Rec> = HashMap::new();
    let mut idx = 0u64;
    for e in &extents {
        if e.offset == u64::MAX {
            idx += e.len / rec_size as u64;
            continue;
        }
        let mut done = 0u64;
        while done + rec_size as u64 <= e.len {
            let n = (e.len - done).min(4 << 20) / rec_size as u64 * rec_size as u64;
            let Ok(blk) = src.read_vec(e.offset + done, n as usize) else {
                break;
            };
            for (k, ch) in blk.chunks_exact(rec_size).enumerate() {
                let mut v = ch.to_vec();
                if fixup(&mut v, bps as usize) {
                    if let Some(r) = parse_record(&v, cluster) {
                        recs.insert(idx + k as u64, r);
                    }
                }
            }
            idx += n / rec_size as u64;
            done += n;
        }
    }
    let path_of = |mut id: u64| -> String {
        let mut parts: Vec<&str> = vec![];
        for _ in 0..64 {
            match recs.get(&id) {
                Some(r) if id != 5 => {
                    parts.push(&r.name);
                    id = r.parent;
                }
                Some(_) => break,
                None => {
                    parts.push("$Orphan");
                    break;
                }
            }
        }
        parts.reverse();
        format!("/{}", parts.join("/"))
    };
    let mut out = vec![];
    let mut keys: Vec<_> = recs.keys().copied().collect();
    keys.sort_unstable();
    for id in keys {
        let r = &recs[&id];
        if id < 16 || r.dir || (only_deleted && r.in_use) || !r.has_data || r.name.starts_with('$')
        {
            continue;
        }
        let ext = r
            .name
            .rsplit_once('.')
            .map(|x| x.1.to_lowercase())
            .unwrap_or_default();
        let mut q: i32 = if r.in_use { 100 } else { 90 };
        let mut note = String::new();
        if r.compressed {
            q = 10;
            note = "compressed NTFS file: raw clusters, not decompressed".into();
        }
        if !r.in_use && r.inline.is_none() {
            // clusters may have been reused: check whether the allocated runs are all inside the volume
            if r.extents
                .iter()
                .any(|e| e.offset != u64::MAX && e.offset + e.len > src.size())
            {
                q = 5;
                note = "data runs point outside the volume".into();
            }
            if r.extents.len() > 1 {
                q -= 10;
            }
        }
        out.push(FoundFile {
            id: 0,
            origin: Origin::Ntfs,
            name: r.name.clone(),
            path: path_of(id),
            kind: ext,
            size: r.size,
            modified_unix: r.mtime,
            deleted: !r.in_use,
            extents: r.extents.clone(),
            inline_data: r.inline.clone(),
            quality: q.clamp(0, 100) as u8,
            note,
        });
    }
    Ok(out)
}
