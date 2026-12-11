//! ext2/3/4 quick recovery: inode table scan (dtime != 0 = deleted), directory entries (including
//! hidden/slack ones) for names, and older inode copies found in the journal.
use super::source::ReadOnlySource;
use super::{Extent, FoundFile, Origin, RecoverError};
use std::collections::HashMap;

fn u16le(b: &[u8], o: usize) -> u64 {
    u16::from_le_bytes([b[o], b[o + 1]]) as u64
}
fn u32le(b: &[u8], o: usize) -> u64 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as u64
}
fn u32be(b: &[u8], o: usize) -> u64 {
    u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as u64
}

struct Fs<'a> {
    src: &'a dyn ReadOnlySource,
    bs: u64,
    ipg: u64,
    isz: u64,
    itables: Vec<u64>,
    first_data_block: u64,
    journal_ino: u64,
}

#[derive(Clone, Debug)]
struct Inode {
    ino: u64,
    mode: u64,
    size: u64,
    mtime: i64,
    dtime: u64,
    links: u64,
    extents: Vec<Extent>,
    intact: bool,
}

/// Extents of an inode via the extent tree (or the classic block map). `intact` is false when the
/// mapping is empty/inconsistent, which is the usual state after a delete.
fn map_blocks(fs: &Fs, i_block: &[u8], flags: u64, size: u64) -> (Vec<Extent>, bool) {
    let mut out: Vec<Extent> = vec![];
    let push = |out: &mut Vec<Extent>, blk: u64, n: u64| {
        let (o, l) = (blk * fs.bs, n * fs.bs);
        match out.last_mut() {
            Some(x) if x.offset + x.len == o => x.len += l,
            _ => out.push(Extent { offset: o, len: l }),
        }
    };
    if flags & 0x80000 != 0 {
        fn walk(fs: &Fs, node: &[u8], depth: u32, out: &mut Vec<(u64, u64, u64)>) -> bool {
            if node.len() < 12 || u16le(node, 0) != 0xF30A {
                return false;
            }
            let (n, lvl) = (u16le(node, 2) as usize, u16le(node, 6));
            if depth > 5 || 12 + n * 12 > node.len() {
                return false;
            }
            for k in 0..n {
                let e = &node[12 + k * 12..24 + k * 12];
                if lvl == 0 {
                    let (lb, mut len, st) =
                        (u32le(e, 0), u16le(e, 4), (u16le(e, 6) << 32) | u32le(e, 8));
                    if len > 32768 {
                        len -= 32768; // uninitialised extent: still the allocated blocks
                    }
                    out.push((lb, len, st));
                } else {
                    let child = (u16le(e, 10) << 32) | u32le(e, 4);
                    let Ok(b) = fs.src.read_vec(child * fs.bs, fs.bs as usize) else {
                        return false;
                    };
                    if !walk(fs, &b, depth + 1, out) {
                        return false;
                    }
                }
            }
            true
        }
        let mut ex = vec![];
        if !walk(fs, i_block, 0, &mut ex) || ex.is_empty() {
            return (vec![], false);
        }
        ex.sort_unstable();
        let mut next_lb = 0;
        for (lb, len, st) in ex {
            if lb > next_lb {
                out.push(Extent {
                    offset: u64::MAX,
                    len: (lb - next_lb) * fs.bs,
                });
            }
            push(&mut out, st, len);
            next_lb = lb + len;
        }
    } else {
        // classic: 12 direct + indirect, double, triple
        let blocks: Vec<u64> = (0..15).map(|i| u32le(i_block, i * 4)).collect();
        let per = fs.bs / 4;
        let mut list: Vec<u64> = blocks[..12].to_vec();
        fn ind(fs: &Fs, blk: u64, lvl: u32, per: u64, list: &mut Vec<u64>) {
            if blk == 0 || blk * fs.bs + fs.bs > fs.src.size() {
                list.extend(std::iter::repeat_n(0, per.pow(lvl) as usize));
                return;
            }
            let Ok(b) = fs.src.read_vec(blk * fs.bs, fs.bs as usize) else {
                return;
            };
            for k in 0..per as usize {
                let v = u32le(&b, k * 4);
                if lvl == 1 {
                    list.push(v)
                } else {
                    ind(fs, v, lvl - 1, per, list)
                }
                if list.len() > 1 << 22 {
                    return;
                }
            }
        }
        let need = size.div_ceil(fs.bs) as usize;
        for (lvl, b) in [(1u32, blocks[12]), (2, blocks[13]), (3, blocks[14])] {
            if list.len() >= need {
                break;
            }
            ind(fs, b, lvl, per, &mut list);
        }
        list.truncate(need);
        for b in list {
            if b == 0 {
                out.push(Extent {
                    offset: u64::MAX,
                    len: fs.bs,
                });
            } else {
                push(&mut out, b, 1);
            }
        }
        if out.iter().all(|e| e.offset == u64::MAX) {
            return (vec![], false);
        }
    }
    // trim to the file size
    let mut left = size;
    for e in out.iter_mut() {
        e.len = e.len.min(left);
        left -= e.len;
    }
    out.retain(|e| e.len > 0);
    let covered: u64 = out.iter().map(|e| e.len).sum();
    (out, covered >= size)
}

fn parse_inode(fs: &Fs, ino: u64, b: &[u8]) -> Option<Inode> {
    if b.len() < 128 {
        return None;
    }
    let mode = u16le(b, 0);
    let flags = u32le(b, 32);
    let mut size = u32le(b, 4);
    if mode & 0xF000 == 0x8000 {
        size |= u32le(b, 108) << 32;
    }
    let (extents, intact) =
        if size > 0 && matches!(mode & 0xF000, 0x8000 | 0x4000) && size < (1 << 40) {
            map_blocks(fs, &b[40..100], flags, size)
        } else {
            (vec![], size == 0)
        };
    Some(Inode {
        ino,
        mode,
        size,
        mtime: u32le(b, 16) as i64,
        dtime: u32le(b, 20),
        links: u16le(b, 26),
        extents,
        intact,
    })
}

fn load(src: &dyn ReadOnlySource) -> Result<Fs<'_>, RecoverError> {
    let sb = src.read_vec(1024, 1024)?;
    if sb.len() < 1024 || u16le(&sb, 56) != 0xEF53 {
        return Err(RecoverError::Fs("not ext2/3/4".into()));
    }
    let bs = 1024u64 << u32le(&sb, 24);
    let (blocks, bpg, ipg) = (u32le(&sb, 4), u32le(&sb, 32), u32le(&sb, 40));
    let rev = u32le(&sb, 76);
    let isz = if rev >= 1 { u16le(&sb, 88) } else { 128 };
    let incompat = u32le(&sb, 96);
    let desc = if incompat & 0x80 != 0 {
        u16le(&sb, 254).max(64)
    } else {
        32
    };
    let first = u32le(&sb, 20);
    let groups = blocks.div_ceil(bpg.max(1));
    if bpg == 0 || ipg == 0 || groups > 1 << 20 || !(128..=4096).contains(&isz) {
        return Err(RecoverError::Fs("bad superblock".into()));
    }
    let gdt_blk = if bs == 1024 { 2 } else { 1 };
    let gdt = src.read_vec(gdt_blk * bs, (groups * desc) as usize)?;
    let mut itables = vec![];
    for g in 0..groups as usize {
        let d = &gdt[g * desc as usize..(g + 1) * desc as usize];
        let mut t = u32le(d, 8);
        if desc >= 64 {
            t |= u32le(d, 0x28) << 32;
        }
        itables.push(t);
    }
    Ok(Fs {
        src,
        bs,
        ipg,
        isz,
        itables,
        first_data_block: first,
        journal_ino: u32le(&sb, 224),
    })
}

fn read_inode(fs: &Fs, ino: u64) -> Option<Vec<u8>> {
    let (g, i) = ((ino - 1) / fs.ipg, (ino - 1) % fs.ipg);
    let t = *fs.itables.get(g as usize)?;
    fs.src
        .read_vec(t * fs.bs + i * fs.isz, fs.isz as usize)
        .ok()
}

/// Directory entries of one directory block, including entries hidden in the slack of others.
fn dir_entries(buf: &[u8], out: &mut Vec<(u64, String, bool)>) {
    let mut o = 0;
    while o + 8 <= buf.len() {
        let (ino, rl, nl) = (
            u32le(buf, o),
            u16le(buf, o + 4) as usize,
            buf[o + 6] as usize,
        );
        if rl < 8 || rl % 4 != 0 || o + rl > buf.len() {
            break;
        }
        let used = (8 + nl + 3) & !3;
        if ino != 0 && nl > 0 && 8 + nl <= rl {
            out.push((
                ino,
                String::from_utf8_lossy(&buf[o + 8..o + 8 + nl]).into_owned(),
                false,
            ));
        }
        // anything after `used` inside this record is slack that may hold deleted entries
        let mut s = o + used;
        while s + 8 <= o + rl {
            let (i2, r2, n2) = (
                u32le(buf, s),
                u16le(buf, s + 4) as usize,
                buf[s + 6] as usize,
            );
            if r2 < 8 || r2 % 4 != 0 || s + r2 > o + rl || 8 + n2 > r2 || n2 == 0 {
                break;
            }
            if i2 != 0 {
                out.push((
                    i2,
                    String::from_utf8_lossy(&buf[s + 8..s + 8 + n2]).into_owned(),
                    true,
                ));
            }
            s += (8 + n2 + 3) & !3;
        }
        o += rl;
    }
}

/// Older copies of inode-table blocks stored in the journal: (fs block number, journal offset).
fn journal_blocks(fs: &Fs) -> Vec<(u64, u64, u64)> {
    let mut out = vec![];
    let Some(raw) = read_inode(fs, fs.journal_ino.max(8)) else {
        return out;
    };
    let Some(j) = parse_inode(fs, 8, &raw) else {
        return out;
    };
    let mut jblocks: Vec<u64> = vec![];
    for e in &j.extents {
        if e.offset != u64::MAX {
            jblocks.extend((0..e.len.div_ceil(fs.bs)).map(|k| e.offset / fs.bs + k));
        } else {
            jblocks.extend(std::iter::repeat_n(0, e.len.div_ceil(fs.bs) as usize));
        }
    }
    let Some(&b0) = jblocks.first() else {
        return out;
    };
    let Ok(jsb) = fs.src.read_vec(b0 * fs.bs, 1024) else {
        return out;
    };
    if u32be(&jsb, 0) != 0xC03B3998 {
        return out;
    }
    let (jbs, first) = (u32be(&jsb, 12), u32be(&jsb, 20) as usize);
    let (incompat, v3) = (u32be(&jsb, 40), u32be(&jsb, 4) == 4);
    if jbs != fs.bs {
        return out;
    }
    let (b64, csum_v3, csum_v2) = (incompat & 2 != 0, incompat & 0x10 != 0, incompat & 8 != 0);
    let tag_sz = if csum_v3 {
        16
    } else {
        8 + if b64 { 4 } else { 0 } + if csum_v2 { 2 } else { 0 }
    };
    let _ = v3;
    let mut idx = first;
    let mut guard = 0;
    while idx < jblocks.len() && guard < 2_000_000 {
        guard += 1;
        let Ok(h) = fs.src.read_vec(jblocks[idx] * fs.bs, fs.bs as usize) else {
            break;
        };
        if u32be(&h, 0) != 0xC03B3998 {
            idx += 1;
            continue;
        }
        match u32be(&h, 4) {
            1 => {
                let mut p = 12;
                let mut n = 0;
                loop {
                    if p + tag_sz > h.len() {
                        break;
                    }
                    let blk = u32be(&h, p) | if b64 { u32be(&h, p + 8) << 32 } else { 0 };
                    let flags = if csum_v3 {
                        u32be(&h, p + 4)
                    } else {
                        u16le_be(&h, p + 6)
                    };
                    n += 1;
                    if idx + n < jblocks.len() {
                        out.push((blk, jblocks[idx + n] * fs.bs, u32be(&h, 8)));
                    }
                    p += tag_sz;
                    if flags & 2 == 0 {
                        p += 16; // UUID follows unless SAME_UUID
                    }
                    if flags & 8 != 0 {
                        break;
                    }
                }
                idx += n + 1;
            }
            _ => idx += 1,
        }
    }
    out
}
fn u16le_be(b: &[u8], o: usize) -> u64 {
    u16::from_be_bytes([b[o], b[o + 1]]) as u64
}

pub fn scan(src: &dyn ReadOnlySource, only_deleted: bool) -> Result<Vec<FoundFile>, RecoverError> {
    let fs = load(src)?;
    let mut inodes: Vec<Inode> = vec![];
    for g in 0..fs.itables.len() as u64 {
        let t = fs.itables[g as usize];
        if t == 0 || t * fs.bs + fs.ipg * fs.isz > src.size() {
            continue;
        }
        let tab = src.read_vec(t * fs.bs, (fs.ipg * fs.isz) as usize)?;
        for (i, raw) in tab.chunks_exact(fs.isz as usize).enumerate() {
            if raw[..128].iter().all(|&b| b == 0) {
                continue;
            }
            if let Some(n) = parse_inode(&fs, g * fs.ipg + i as u64 + 1, raw) {
                inodes.push(n);
            }
        }
    }
    // names: parent directory entries from live directories
    let mut names: HashMap<u64, (u64, String)> = HashMap::new();
    let mut dir_of: HashMap<u64, u64> = HashMap::new();
    for d in inodes
        .iter()
        .filter(|n| n.mode & 0xF000 == 0x4000 && n.dtime == 0 && n.links > 0)
    {
        for e in d.extents.iter().filter(|e| e.offset != u64::MAX) {
            let mut o = 0;
            while o < e.len {
                let Ok(b) = src.read_vec(e.offset + o, fs.bs as usize) else {
                    break;
                };
                let mut ents = vec![];
                dir_entries(&b, &mut ents);
                for (ino, name, hidden) in ents {
                    if name == "." || name == ".." {
                        continue;
                    }
                    if !hidden || !names.contains_key(&ino) {
                        names.insert(ino, (d.ino, name));
                    }
                    dir_of.entry(ino).or_insert(d.ino);
                }
                o += fs.bs;
            }
        }
    }
    let path_of = |ino: u64| -> (String, String) {
        let (mut cur, mut parts, mut name) = (ino, vec![], String::new());
        for k in 0..64 {
            match names.get(&cur) {
                Some((p, n)) => {
                    if k == 0 {
                        name = n.clone();
                    }
                    parts.push(n.clone());
                    if *p == 2 {
                        break;
                    }
                    cur = *p;
                }
                None => {
                    if k == 0 {
                        name = format!("inode_{ino}");
                        parts.push(name.clone());
                    }
                    break;
                }
            }
        }
        parts.reverse();
        (name, format!("/{}", parts.join("/")))
    };
    let mut out = vec![];
    let mut seen: HashMap<u64, usize> = HashMap::new();
    let mut add = |n: &Inode, from_journal: bool, out: &mut Vec<FoundFile>| {
        if n.mode & 0xF000 != 0x8000 || n.ino < 11 {
            return;
        }
        let deleted = n.dtime != 0 || n.links == 0 || from_journal;
        if only_deleted && !deleted {
            return;
        }
        let (name, path) = path_of(n.ino);
        let mut q: i32 = if !deleted {
            100
        } else if n.intact && !n.extents.is_empty() {
            85
        } else {
            0
        };
        let mut note = String::new();
        if deleted && n.extents.is_empty() {
            note = "block pointers were cleared by the delete".into();
        }
        if from_journal {
            note =
                "older inode copy from the journal: size/extents may be from before the last write"
                    .into();
            q = if n.intact { 45 } else { 0 };
        }
        if n.extents.len() > 1 {
            q -= 5;
        }
        if n.size == 0 {
            q = 0;
        }
        let f = FoundFile {
            id: 0,
            origin: Origin::Ext4,
            name: name.clone(),
            path,
            kind: name
                .rsplit_once('.')
                .map(|x| x.1.to_lowercase())
                .unwrap_or_default(),
            size: n.size,
            modified_unix: Some(n.mtime),
            deleted,
            extents: n.extents.clone(),
            inline_data: None,
            quality: q.clamp(0, 100) as u8,
            note,
        };
        match seen.get(&n.ino) {
            // journal copies arrive oldest-first: a later intact copy replaces an earlier one
            Some(&i)
                if out[i].quality > f.quality || (out[i].quality == f.quality && !from_journal) => {
            }
            Some(&i) => out[i] = f,
            None => {
                seen.insert(n.ino, out.len());
                out.push(f);
            }
        }
    };
    for n in &inodes {
        add(n, false, &mut out);
    }
    // journal: older copies of inode table blocks
    let itab_ranges: Vec<(u64, u64)> = fs
        .itables
        .iter()
        .map(|&t| (t, t + (fs.ipg * fs.isz).div_ceil(fs.bs)))
        .collect();
    let mut jb = journal_blocks(&fs);
    jb.sort_by_key(|x| x.2); // oldest transaction first
    for (blk, joff, _seq) in jb {
        if let Some(g) = itab_ranges.iter().position(|&(a, b)| blk >= a && blk < b) {
            let Ok(data) = src.read_vec(joff, fs.bs as usize) else {
                continue;
            };
            let per = fs.bs / fs.isz;
            for (k, raw) in data.chunks_exact(fs.isz as usize).enumerate() {
                let ino = g as u64 * fs.ipg + (blk - itab_ranges[g].0) * per + k as u64 + 1;
                if raw[..128].iter().all(|&b| b == 0) {
                    continue;
                }
                if let Some(mut n) = parse_inode(&fs, ino, raw) {
                    // the journal copy predates the delete: usable only if the current inode lost its map
                    if n.intact && !n.extents.is_empty() {
                        n.dtime = 1;
                        add(&n, true, &mut out);
                    }
                }
            }
        }
    }
    let _ = fs.first_data_block;
    Ok(out)
}
