//! Deep scan ("carving"): finds files by signature and works out their real length from the format.
use super::sig::{Sig, Sizer, SIGS};
use super::source::ReadOnlySource;
use super::{Extent, FoundFile, Origin, RecoverError};
use flate2::Crc;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

/// Small read cache so format walkers can ask for single bytes cheaply.
struct Cache<'a> {
    src: &'a dyn ReadOnlySource,
    base: RefCell<u64>,
    buf: RefCell<Vec<u8>>,
    blk: usize,
}
const CBLK: usize = 256 * 1024;

impl<'a> Cache<'a> {
    fn new(src: &'a dyn ReadOnlySource) -> Self {
        Self::with_block(src, CBLK)
    }
    fn with_block(src: &'a dyn ReadOnlySource, blk: usize) -> Self {
        Cache {
            src,
            base: RefCell::new(u64::MAX),
            buf: RefCell::new(vec![]),
            blk,
        }
    }
    fn fill(&self, pos: u64) -> bool {
        if pos >= self.src.size() {
            return false;
        }
        let b = pos / self.blk as u64 * self.blk as u64;
        let n = self.blk.min((self.src.size() - b) as usize);
        let mut v = vec![0u8; n];
        let mut done = 0;
        while done < n {
            match self.src.read_at(b + done as u64, &mut v[done..]) {
                Ok(0) | Err(_) => break,
                Ok(k) => done += k,
            }
        }
        v.truncate(done);
        *self.base.borrow_mut() = b;
        *self.buf.borrow_mut() = v;
        pos < b + done as u64
    }
    fn u8(&self, pos: u64) -> Option<u8> {
        let ok = {
            let b = *self.base.borrow();
            pos >= b && pos - b < self.buf.borrow().len() as u64
        };
        if !ok && !self.fill(pos) {
            return None;
        }
        Some(self.buf.borrow()[(pos - *self.base.borrow()) as usize])
    }
    fn bytes(&self, pos: u64, len: usize) -> Option<Vec<u8>> {
        if pos.checked_add(len as u64)? > self.src.size() {
            return None;
        }
        let mut v = vec![0u8; len];
        self.src.read_exact_at(pos, &mut v).ok()?;
        Some(v)
    }
    fn le16(&self, p: u64) -> Option<u16> {
        Some(u16::from_le_bytes(self.bytes(p, 2)?.try_into().ok()?))
    }
    fn le32(&self, p: u64) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(p, 4)?.try_into().ok()?))
    }
    fn le64(&self, p: u64) -> Option<u64> {
        Some(u64::from_le_bytes(self.bytes(p, 8)?.try_into().ok()?))
    }
    fn be16(&self, p: u64) -> Option<u16> {
        Some(u16::from_be_bytes(self.bytes(p, 2)?.try_into().ok()?))
    }
    fn be32(&self, p: u64) -> Option<u32> {
        Some(u32::from_be_bytes(self.bytes(p, 4)?.try_into().ok()?))
    }
    fn be64(&self, p: u64) -> Option<u64> {
        Some(u64::from_be_bytes(self.bytes(p, 8)?.try_into().ok()?))
    }
    /// First occurrence of `pat` in [from, to).
    fn find(&self, from: u64, to: u64, pat: &[u8]) -> Option<u64> {
        let to = to.min(self.src.size());
        let mut p = from;
        let mut carry: Vec<u8> = vec![];
        while p < to {
            let n = ((to - p) as usize).min(1 << 20);
            let mut v = std::mem::take(&mut carry);
            let off0 = p - v.len() as u64;
            let mut chunk = vec![0u8; n];
            self.src.read_exact_at(p, &mut chunk).ok()?;
            v.extend_from_slice(&chunk);
            if let Some(i) = v.windows(pat.len()).position(|w| w == pat) {
                return Some(off0 + i as u64);
            }
            let keep = pat.len().saturating_sub(1).min(v.len());
            carry = v[v.len() - keep..].to_vec();
            p += n as u64;
        }
        None
    }
}

#[derive(Debug, Clone)]
pub struct Carved {
    pub size: u64,
    pub ext: String,
    pub quality: u8,
}

fn ok(size: u64, ext: &str, q: u8) -> Option<Carved> {
    Some(Carved {
        size,
        ext: ext.into(),
        quality: q,
    })
}

pub fn matches_at(sig: &Sig, buf: &[u8], i: usize) -> bool {
    let s = i + sig.off;
    buf.len() >= s + sig.header.len() && &buf[s..s + sig.header.len()] == sig.header
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = Crc::new();
    c.update(data);
    c.sum()
}

// ---------------- format walkers ----------------

/// JPEG structure walk. `resume` = Some(pos) continues inside entropy-coded data (second fragment search).
/// `fail` receives the position where the structure stopped making sense.
fn jpeg_walk(c: &Cache, st: u64, max: u64, resume: Option<u64>, fail: &mut u64) -> Option<Carved> {
    let mut pos = resume.unwrap_or(st + 2);
    let mut sof = resume.is_some();
    let mut in_scan = resume.is_some();
    loop {
        *fail = pos;
        if pos - st > max {
            return None;
        }
        if !in_scan {
            if c.u8(pos)? != 0xFF {
                return None;
            }
            while c.u8(pos)? == 0xFF {
                pos += 1;
            }
            let m = c.u8(pos)?;
            pos += 1;
            match m {
                0x00 => return None,
                0x01 | 0xD0..=0xD8 => continue,
                0xD9 => return if sof { ok(pos - st, "jpg", 95) } else { None },
                _ => {}
            }
            let len = c.be16(pos)? as u64;
            if len < 2 {
                return None;
            }
            if matches!(m, 0xC0..=0xCF) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
                sof = true;
            }
            pos += len;
            if m != 0xDA {
                continue;
            }
        }
        in_scan = false;
        let mut zrun = 0u32;
        loop {
            *fail = pos;
            if pos - st > max {
                return None;
            }
            let b = c.u8(pos)?;
            // entropy-coded data never holds long zero runs: that is a gap (free space / another file)
            zrun = if b == 0 { zrun + 1 } else { 0 };
            if zrun >= 1024 {
                *fail = pos - 1023;
                return None;
            }
            if b == 0xFF {
                let n = c.u8(pos + 1)?;
                if n == 0x00 || (0xD0..=0xD7).contains(&n) {
                    pos += 2;
                } else if n == 0xFF {
                    pos += 1;
                } else {
                    break;
                }
            } else {
                pos += 1;
            }
        }
    }
}

fn jpeg(c: &Cache, st: u64, max: u64) -> Option<Carved> {
    jpeg_walk(c, st, max, None, &mut 0)
}

fn png(c: &Cache, st: u64, max: u64) -> Option<Carved> {
    let mut pos = st + 8;
    let mut first = true;
    loop {
        if pos - st > max {
            return None;
        }
        let len = c.be32(pos)? as u64;
        let ty = c.bytes(pos + 4, 4)?;
        if !ty.iter().all(|b| b.is_ascii_alphabetic()) || len > 0x7FFF_FFFF {
            return None;
        }
        if first && (&ty[..] != b"IHDR" || len != 13) {
            return None;
        }
        first = false;
        let mut crc = Crc::new();
        crc.update(&ty);
        let mut off = pos + 8;
        let end = off + len;
        while off < end {
            let n = ((end - off) as usize).min(1 << 20);
            crc.update(&c.bytes(off, n)?);
            off += n as u64;
        }
        if c.be32(end)? != crc.sum() {
            return None;
        }
        pos = end + 4;
        if &ty[..] == b"IEND" {
            return ok(pos - st, "png", 95);
        }
    }
}

fn skip_subblocks(c: &Cache, mut pos: u64) -> Option<u64> {
    loop {
        let n = c.u8(pos)? as u64;
        pos += 1;
        if n == 0 {
            return Some(pos);
        }
        pos += n;
    }
}

fn gif(c: &Cache, st: u64, max: u64) -> Option<Carved> {
    let flags = c.u8(st + 10)?;
    let mut pos = st + 13;
    if flags & 0x80 != 0 {
        pos += 3 * (1u64 << ((flags & 7) + 1));
    }
    loop {
        if pos - st > max {
            return None;
        }
        match c.u8(pos)? {
            0x3B => return ok(pos + 1 - st, "gif", 95),
            0x21 => pos = skip_subblocks(c, pos + 2)?,
            0x2C => {
                let f = c.u8(pos + 9)?;
                pos += 10;
                if f & 0x80 != 0 {
                    pos += 3 * (1u64 << ((f & 7) + 1));
                }
                pos = skip_subblocks(c, pos + 1)?;
            }
            _ => return None,
        }
    }
}

fn bmp(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    let size = c.le32(st + 2)? as u64;
    let res = c.le32(st + 6)?;
    let off = c.le32(st + 10)? as u64;
    let dib = c.le32(st + 14)?;
    if res != 0 || !matches!(dib, 12 | 40 | 52 | 56 | 64 | 108 | 124) || off >= size || size < 26 {
        return None;
    }
    ok(size, "bmp", 85)
}

fn pdf(c: &Cache, st: u64, max: u64) -> Option<Carved> {
    let limit = (st + max).min(c.src.size());
    let next_hdr = c.find(st + 512, limit, b"%PDF-").unwrap_or(limit);
    let mut last = None;
    let mut from = st + 8;
    while let Some(p) = c.find(from, next_hdr, b"%%EOF") {
        last = Some(p + 5);
        from = p + 5;
    }
    let mut end = last?;
    // swallow the trailing end-of-line
    for _ in 0..2 {
        if matches!(c.u8(end), Some(b'\r') | Some(b'\n')) {
            end += 1;
        }
    }
    ok(end - st, "pdf", 90)
}

fn classify_zip(c: &Cache, st: u64, cd_off: u64, cd_size: u64) -> String {
    let n = cd_size.min(4 << 20) as usize;
    let Some(cd) = c.bytes(st + cd_off, n) else {
        return "zip".into();
    };
    let (mut p, mut names) = (0usize, String::new());
    while p + 46 <= cd.len() && &cd[p..p + 4] == b"PK\x01\x02" {
        let nl = u16::from_le_bytes([cd[p + 28], cd[p + 29]]) as usize;
        let el = u16::from_le_bytes([cd[p + 30], cd[p + 31]]) as usize;
        let cl = u16::from_le_bytes([cd[p + 32], cd[p + 33]]) as usize;
        if p + 46 + nl > cd.len() {
            break;
        }
        names.push_str(&String::from_utf8_lossy(&cd[p + 46..p + 46 + nl]));
        names.push('\n');
        p += 46 + nl + el + cl;
    }
    let has = |s: &str| names.contains(s);
    if has("AndroidManifest.xml") {
        "apk".into()
    } else if has("[Content_Types].xml") && has("word/") {
        "docx".into()
    } else if has("[Content_Types].xml") && has("xl/") {
        "xlsx".into()
    } else if has("[Content_Types].xml") && has("ppt/") {
        "pptx".into()
    } else if has("META-INF/manifest.xml") && has("content.xml") {
        let nl = c.le16(st + 26).unwrap_or(0) as u64;
        let el = c.le16(st + 28).unwrap_or(0) as u64;
        let mime = c
            .bytes(st + 30 + nl + el, 80)
            .map(|b| String::from_utf8_lossy(&b).to_string())
            .unwrap_or_default();
        if mime.contains("spreadsheet") {
            "ods".into()
        } else if mime.contains("presentation") {
            "odp".into()
        } else {
            "odt".into()
        }
    } else if has("META-INF/MANIFEST.MF") {
        "jar".into()
    } else {
        "zip".into()
    }
}

fn zip(c: &Cache, st: u64, max: u64) -> Option<Carved> {
    let limit = (st + max).min(c.src.size());
    let mut from = st + 30;
    while let Some(p) = c.find(from, limit, b"PK\x05\x06") {
        if let (Some(cd_size), Some(cd_off), Some(cl)) =
            (c.le32(p + 12), c.le32(p + 16), c.le16(p + 20))
        {
            if st + cd_off as u64 + cd_size as u64 == p
                && c.bytes(st + cd_off as u64, 4).as_deref() == Some(b"PK\x01\x02")
            {
                let end = p + 22 + cl as u64;
                if end <= c.src.size() {
                    return ok(
                        end - st,
                        &classify_zip(c, st, cd_off as u64, cd_size as u64),
                        95,
                    );
                }
            }
        }
        from = p + 1;
    }
    None
}

fn ole2(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    let shift = c.le16(st + 0x1E)?;
    if !(7..=16).contains(&shift) {
        return None;
    }
    let ss = 1u64 << shift;
    let nfat = c.le32(st + 0x2C)? as u64;
    let dir0 = c.le32(st + 0x30)? as u64;
    if nfat == 0 || nfat > 109 {
        return None;
    }
    let mut max_idx = 0u64;
    let mut fat_all: Vec<u32> = vec![];
    for i in 0..nfat {
        let sid = c.le32(st + 0x4C + i * 4)? as u64;
        let sec = c.bytes(st + (sid + 1) * ss, ss as usize)?;
        for k in 0..(ss as usize / 4) {
            let v = u32::from_le_bytes(sec[k * 4..k * 4 + 4].try_into().ok()?);
            let idx = i * (ss / 4) + k as u64;
            if v != 0xFFFF_FFFF {
                max_idx = max_idx.max(idx);
            }
            fat_all.push(v);
        }
    }
    let mut ext = "ole";
    let mut sid = dir0;
    for _ in 0..64 {
        let Some(sec) = c.bytes(st + (sid + 1) * ss, ss as usize) else {
            break;
        };
        for e in sec.chunks(128) {
            let nl = u16::from_le_bytes([e[64], e[65]]) as usize;
            if (2..=64).contains(&nl) {
                let name: String = e[..nl - 2]
                    .chunks(2)
                    .map(|p| {
                        char::from_u32(
                            u16::from_le_bytes([p[0], p.get(1).copied().unwrap_or(0)]) as u32
                        )
                        .unwrap_or('?')
                    })
                    .collect();
                match name.as_str() {
                    "WordDocument" => ext = "doc",
                    "Workbook" | "Book" => ext = "xls",
                    "PowerPoint Document" => ext = "ppt",
                    _ => {}
                }
            }
        }
        match fat_all.get(sid as usize) {
            Some(&n) if n < 0xFFFF_FFF0 => sid = n as u64,
            _ => break,
        }
    }
    ok((max_idx + 2) * ss, ext, 85)
}

fn riff(c: &Cache, st: u64, max: u64) -> Option<Carved> {
    let size = c.le32(st + 4)? as u64 + 8;
    let ext = match c.bytes(st + 8, 4)?.as_slice() {
        b"WAVE" => "wav",
        b"AVI " => "avi",
        b"WEBP" => "webp",
        _ => return None,
    };
    if size < 44 || size > max || st + size > c.src.size() {
        return None;
    }
    ok(size, ext, 90)
}

fn mp4(c: &Cache, st: u64, max: u64) -> Option<Carved> {
    let hdr = st; // `ftyp` is at +4, the file starts one u32 earlier (carve passes st = file start)
    let brand = c.bytes(hdr + 8, 4)?;
    let (mut pos, mut moov, mut boxes) = (hdr, false, 0);
    while pos - hdr < max {
        let sz = c.be32(pos)? as u64;
        let ty = c.bytes(pos + 4, 4)?;
        let (len, ok_ty) = match &ty[..] {
            b"ftyp" | b"moov" | b"mdat" | b"free" | b"skip" | b"wide" | b"uuid" | b"moof"
            | b"mfra" | b"styp" | b"sidx" | b"pnot" | b"meta" | b"udta" => {
                if &ty[..] == b"moov" || &ty[..] == b"moof" {
                    moov = true;
                }
                (if sz == 1 { c.be64(pos + 8)? } else { sz }, true)
            }
            _ => (0, false),
        };
        if !ok_ty || len < 8 || pos + len > c.src.size() {
            break;
        }
        boxes += 1;
        pos += len;
    }
    if !moov || boxes < 2 {
        return None;
    }
    let ext = match &brand[..] {
        b"qt  " => "mov",
        b"M4A " => "m4a",
        _ => "mp4",
    };
    ok(pos - hdr, ext, 90)
}

fn mp3_frame(h: &[u8]) -> Option<u64> {
    if h.len() < 4 || h[0] != 0xFF || h[1] & 0xE0 != 0xE0 {
        return None;
    }
    let ver = (h[1] >> 3) & 3;
    let layer = (h[1] >> 1) & 3;
    if ver == 1 || layer != 1 {
        return None;
    }
    let br = (h[2] >> 4) as usize;
    let sr = ((h[2] >> 2) & 3) as usize;
    if br == 0 || br == 15 || sr == 3 {
        return None;
    }
    const B1: [u64; 15] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ];
    const B2: [u64; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let (bitrate, rate, coef) = if ver == 3 {
        (B1[br], [44100, 48000, 32000][sr], 144)
    } else {
        (B2[br], [22050, 24000, 16000][sr] >> (ver == 0) as u32, 72)
    };
    Some(coef * bitrate * 1000 / rate + ((h[2] >> 1) & 1) as u64)
}

fn mp3_walk(c: &Cache, st: u64, max: u64, resume: Option<u64>, fail: &mut u64) -> Option<Carved> {
    let mut pos = st;
    let id3 = c.bytes(st, 3).as_deref() == Some(b"ID3");
    let mut frames = 0;
    let mut after = 0;
    if let Some(p) = resume {
        pos = p;
        frames = 1000;
    } else if id3 {
        let b = c.bytes(st + 6, 4)?;
        if b.iter().any(|x| x & 0x80 != 0) {
            return None;
        }
        pos += 10
            + (((b[0] as u64) << 21) | ((b[1] as u64) << 14) | ((b[2] as u64) << 7) | b[3] as u64);
        if c.u8(st + 5)? & 0x10 != 0 {
            pos += 10;
        }
    }
    while pos - st < max {
        *fail = pos;
        let Some(h) = c.bytes(pos, 4) else { break };
        let Some(l) = mp3_frame(&h) else { break };
        pos += l;
        frames += 1;
        after += 1;
    }
    if resume.is_some() && after < 16 {
        return None; // the joined pieces must keep yielding valid frames
    }
    if frames < if id3 { 3 } else { 8 } || pos > c.src.size() {
        return None;
    }
    if c.bytes(pos, 3).as_deref() == Some(b"TAG") {
        pos += 128;
    }
    ok(pos.min(c.src.size()) - st, "mp3", 85)
}

fn mp3(c: &Cache, st: u64, max: u64) -> Option<Carved> {
    mp3_walk(c, st, max, None, &mut 0)
}

fn sevenz(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    let hdr = c.bytes(st + 12, 20)?;
    if c.le32(st + 8)? != crc32(&hdr) {
        return None;
    }
    let off = u64::from_le_bytes(hdr[0..8].try_into().ok()?);
    let size = u64::from_le_bytes(hdr[8..16].try_into().ok()?);
    let total = 32 + off + size;
    if st + total > c.src.size() {
        return None;
    }
    ok(total, "7z", 98)
}

fn sqlite(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    let ps = match c.be16(st + 16)? {
        1 => 65536u64,
        v if v >= 512 && v.is_power_of_two() => v as u64,
        _ => return None,
    };
    let pages = c.be32(st + 28)? as u64;
    if pages == 0 || !matches!(c.u8(st + 18)?, 1 | 2) {
        return None;
    }
    let size = ps * pages;
    if st + size > c.src.size() {
        return None;
    }
    ok(size, "sqlite", 95)
}

fn elf(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    let (is64, le) = (c.u8(st + 4)? == 2, c.u8(st + 5)? == 1);
    if !le || !(c.u8(st + 4)? == 1 || is64) {
        return None;
    }
    let (shoff, phoff, phentsize, phnum, shentsize, shnum) = if is64 {
        (
            c.le64(st + 0x28)?,
            c.le64(st + 0x20)?,
            c.le16(st + 0x36)? as u64,
            c.le16(st + 0x38)? as u64,
            c.le16(st + 0x3A)? as u64,
            c.le16(st + 0x3C)? as u64,
        )
    } else {
        (
            c.le32(st + 0x20)? as u64,
            c.le32(st + 0x1C)? as u64,
            c.le16(st + 0x2A)? as u64,
            c.le16(st + 0x2C)? as u64,
            c.le16(st + 0x2E)? as u64,
            c.le16(st + 0x30)? as u64,
        )
    };
    let mut end = shoff + shentsize * shnum;
    for i in 0..phnum.min(256) {
        let p = st + phoff + i * phentsize;
        let (o, f) = if is64 {
            (c.le64(p + 8)?, c.le64(p + 32)?)
        } else {
            (c.le32(p + 4)? as u64, c.le32(p + 16)? as u64)
        };
        end = end.max(o + f);
    }
    if end < 64 || st + end > c.src.size() {
        return None;
    }
    ok(end, "elf", 90)
}

fn pe(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    let lfa = c.le32(st + 0x3C)? as u64;
    if !(64..=0x1000).contains(&lfa) || c.bytes(st + lfa, 4)? != b"PE\0\0" {
        return None;
    }
    let nsec = c.le16(st + lfa + 6)? as u64;
    let opt = c.le16(st + lfa + 20)? as u64;
    let chars = c.le16(st + lfa + 22)?;
    if nsec == 0 || nsec > 96 {
        return None;
    }
    let mut end = 0u64;
    for i in 0..nsec {
        let s = st + lfa + 24 + opt + i * 40;
        end = end.max(c.le32(s + 20)? as u64 + c.le32(s + 16)? as u64);
    }
    // certificate table (data directory #4) lives at a file offset
    if let (Some(co), Some(cs)) = (
        c.le32(
            st + lfa
                + 24
                + if c.le16(st + lfa + 24)? == 0x20B {
                    112
                } else {
                    96
                }
                + 4 * 8,
        ),
        c.le32(
            st + lfa
                + 24
                + if c.le16(st + lfa + 24)? == 0x20B {
                    112
                } else {
                    96
                }
                + 4 * 8
                + 4,
        ),
    ) {
        if co > 0 && cs > 0 && (co as u64) < c.src.size() {
            end = end.max(co as u64 + cs as u64);
        }
    }
    if end < 512 || st + end > c.src.size() {
        return None;
    }
    ok(end, if chars & 0x2000 != 0 { "dll" } else { "exe" }, 90)
}

fn gzip(c: &Cache, st: u64, max: u64) -> Option<Carved> {
    use std::io::Read;
    let n = max.min(c.src.size() - st).min(64 << 20) as usize;
    let data = c.bytes(st, n)?;
    let mut rest: &[u8] = &data;
    let mut dec = flate2::bufread::GzDecoder::new(&mut rest);
    std::io::copy(&mut dec.by_ref().take(1 << 30), &mut std::io::sink()).ok()?;
    drop(dec);
    ok((data.len() - rest.len()) as u64, "gz", 90)
}

fn ogg(c: &Cache, st: u64, max: u64) -> Option<Carved> {
    let mut pos = st;
    let mut pages = 0;
    while pos - st < max {
        if c.bytes(pos, 4)? != b"OggS" {
            return None;
        }
        let ht = c.u8(pos + 5)?;
        let nseg = c.u8(pos + 26)? as u64;
        let lac = c.bytes(pos + 27, nseg as usize)?;
        pos += 27 + nseg + lac.iter().map(|&x| x as u64).sum::<u64>();
        pages += 1;
        if ht & 0x04 != 0 {
            return if pages >= 2 {
                ok(pos - st, "ogg", 90)
            } else {
                None
            };
        }
    }
    None
}

fn iso(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    let vol = c.le32(st + 0x8050)? as u64;
    let bs = c.le16(st + 0x8080)? as u64;
    if vol == 0 || bs == 0 || st + vol * bs > c.src.size() {
        return None;
    }
    ok(vol * bs, "iso", 95)
}

fn tar(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    // `st` is the file start (the "ustar" magic is at +257)
    let mut pos = st;
    let mut n = 0;
    loop {
        let h = c.bytes(pos, 512)?;
        if h.iter().all(|&b| b == 0) {
            return if n > 0 {
                ok(pos + 512 - st, "tar", 90)
            } else {
                None
            };
        }
        let sum: u32 = h
            .iter()
            .enumerate()
            .map(|(i, &b)| {
                if (148..156).contains(&i) {
                    32
                } else {
                    b as u32
                }
            })
            .sum();
        let stored = u32::from_str_radix(
            String::from_utf8_lossy(&h[148..154]).trim_matches(|ch: char| ch == '\0' || ch == ' '),
            8,
        )
        .ok()?;
        if sum != stored {
            return None;
        }
        let size = u64::from_str_radix(
            String::from_utf8_lossy(&h[124..135]).trim_matches(|ch: char| ch == '\0' || ch == ' '),
            8,
        )
        .ok()?;
        pos += 512 + size.div_ceil(512) * 512;
        n += 1;
        if pos > c.src.size() || n > 1_000_000 {
            return None;
        }
    }
}

fn cab(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    let size = c.le32(st + 8)? as u64;
    if size < 36 || st + size > c.src.size() {
        return None;
    }
    ok(size, "cab", 90)
}

fn regf(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    let len = c.le32(st + 0x28)? as u64;
    if len == 0 || st + 4096 + len > c.src.size() {
        return None;
    }
    ok(4096 + len, "regf", 85)
}

fn pst(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    if c.le16(st + 10)? < 23 {
        return None;
    }
    let size = c.le64(st + 0xB8)?;
    if size < 512 || st + size > c.src.size() {
        return None;
    }
    ok(size, "pst", 90)
}

fn midi(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    if c.be32(st + 4)? != 6 {
        return None;
    }
    let tracks = c.be16(st + 10)? as u64;
    let mut pos = st + 14;
    for _ in 0..tracks {
        if c.bytes(pos, 4)? != b"MTrk" {
            return None;
        }
        pos += 8 + c.be32(pos + 4)? as u64;
    }
    if pos > c.src.size() {
        return None;
    }
    ok(pos - st, "mid", 90)
}

fn vint(c: &Cache, pos: u64) -> Option<(u64, u64, bool)> {
    let b = c.u8(pos)?;
    if b == 0 {
        return None;
    }
    let len = b.leading_zeros() as u64 + 1;
    let mut v = (b as u64) & ((1u64 << (8 - len)) - 1);
    let mut unknown = v == (1u64 << (8 - len)) - 1;
    for i in 1..len {
        let x = c.u8(pos + i)? as u64;
        unknown &= x == 0xFF;
        v = (v << 8) | x;
    }
    Some((v, len, unknown))
}

fn mkv(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    let (hs, hl, _) = vint(c, st + 4)?;
    let pos = st + 4 + hl + hs;
    if c.bytes(pos, 4)? != [0x18, 0x53, 0x80, 0x67] {
        return None;
    }
    let (ss, sl, unknown) = vint(c, pos + 4)?;
    if unknown {
        return None; // length unknown: caller falls back to the heuristic sizer
    }
    let total = pos + 4 + sl + ss - st;
    if st + total > c.src.size() {
        return None;
    }
    ok(total, "mkv", 90)
}

fn dex(c: &Cache, st: u64, _max: u64) -> Option<Carved> {
    let size = c.le32(st + 32)? as u64;
    if size < 112 || st + size > c.src.size() {
        return None;
    }
    ok(size, "dex", 90)
}

fn rtf(c: &Cache, st: u64, max: u64) -> Option<Carved> {
    let (mut depth, mut pos, mut esc) = (0i64, st, false);
    while pos - st < max {
        let blk = c.bytes(
            pos,
            ((max - (pos - st)) as usize)
                .min(1 << 16)
                .min((c.src.size() - pos) as usize),
        )?;
        if blk.is_empty() {
            return None;
        }
        for (i, &b) in blk.iter().enumerate() {
            if esc {
                esc = false;
                continue;
            }
            match b {
                b'\\' => esc = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return ok(pos + i as u64 + 1 - st, "rtf", 85);
                    }
                }
                0 => return None,
                _ => {}
            }
        }
        pos += blk.len() as u64;
    }
    None
}

/// Heuristic for formats without a usable length: stop at the next known header (sector aligned),
/// at a run of zero sectors, or at `max`.
fn heuristic(c: &Cache, st: u64, sig: &Sig, align: u64) -> Option<Carved> {
    let limit = (st + sig.max).min(c.src.size());
    let mut pos = st + align.max(sig.min.div_ceil(align) * align);
    let mut zeros = 0;
    while pos < limit {
        let blk = c.bytes(pos, (align as usize).min((c.src.size() - pos) as usize))?;
        if blk.iter().all(|&b| b == 0) {
            zeros += 1;
            if zeros >= 8 {
                pos -= (zeros - 1) * align;
                break;
            }
        } else {
            zeros = 0;
            if SIGS.iter().any(|s| {
                s.sizer != Sizer::Max && matches_at(s, &blk, 0) && s.off == 0 && s.header.len() >= 4
            }) {
                break;
            }
        }
        pos += align;
    }
    let size = (pos - st).max(sig.min);
    if st + size > c.src.size() {
        return None;
    }
    ok(size, sig.ext, 40)
}

pub fn size_of(src: &dyn ReadOnlySource, sig: &Sig, st: u64, align: u64) -> Option<Carved> {
    let c = Cache::new(src);
    let max = sig.max;
    let r = match sig.sizer {
        Sizer::Max => return heuristic(&c, st, sig, align),
        Sizer::Jpeg => jpeg(&c, st, max),
        Sizer::Png => png(&c, st, max),
        Sizer::Gif => gif(&c, st, max),
        Sizer::Bmp => bmp(&c, st, max),
        Sizer::Pdf => pdf(&c, st, max),
        Sizer::Zip => zip(&c, st, max),
        Sizer::Ole2 => ole2(&c, st, max),
        Sizer::Riff => riff(&c, st, max),
        Sizer::Mp4 => mp4(&c, st, max),
        Sizer::Mp3 => mp3(&c, st, max),
        Sizer::SevenZ => sevenz(&c, st, max),
        Sizer::Sqlite => sqlite(&c, st, max),
        Sizer::Elf => elf(&c, st, max),
        Sizer::Pe => pe(&c, st, max),
        Sizer::Gzip => gzip(&c, st, max),
        Sizer::Ogg => ogg(&c, st, max),
        Sizer::Iso => iso(&c, st, max),
        Sizer::Tar => tar(&c, st, max),
        Sizer::Cab => cab(&c, st, max),
        Sizer::Regf => regf(&c, st, max),
        Sizer::Pst => pst(&c, st, max),
        Sizer::Midi => midi(&c, st, max),
        Sizer::Mkv => mkv(&c, st, max).or_else(|| {
            heuristic(&c, st, sig, align).map(|mut x| {
                x.ext = "mkv".into();
                x
            })
        }),
        Sizer::Dex => dex(&c, st, max),
        Sizer::Rtf => rtf(&c, st, max),
    };
    r.filter(|x| x.size >= sig.min && x.size <= sig.max)
}

/// Two byte ranges of the source presented as one contiguous file (for fragment reassembly trials).
struct Concat<'a> {
    inner: &'a dyn ReadOnlySource,
    a: (u64, u64),
    b: (u64, u64),
}
impl ReadOnlySource for Concat<'_> {
    fn size(&self) -> u64 {
        self.a.1 + self.b.1
    }
    fn read_at(&self, off: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        if off >= self.size() {
            return Ok(0);
        }
        if off < self.a.1 {
            let n = buf.len().min((self.a.1 - off) as usize);
            self.inner.read_at(self.a.0 + off, &mut buf[..n])
        } else {
            let o = off - self.a.1;
            let n = buf.len().min((self.b.1 - o) as usize);
            self.inner.read_at(self.b.0 + o, &mut buf[..n])
        }
    }
}

pub struct Bifrag {
    pub first_len: u64,
    pub second_start: u64,
    pub total: u64,
    pub ext: String,
}

/// Basic fragmentation support: a file split in two pieces. The structure walker tells where the
/// first piece stops making sense; we then try every block-aligned start for the second piece and
/// keep the first one for which the whole structure validates (JPEG, MP3).
/// Tries cluster sizes from 512 B up to 4 KiB (finest first: a coarser guess can accept a candidate
/// shifted by a few sectors, which is structurally valid but wrong).
pub fn bifragment(
    src: &dyn ReadOnlySource,
    sig: &Sig,
    st: u64,
    align: u64,
    force: bool,
) -> Option<Bifrag> {
    [512u64, 1024, 2048, 4096]
        .into_iter()
        .filter(|b| *b >= align && st.is_multiple_of(*b))
        .find_map(|b| bifragment_at(src, sig, st, b, force))
}

fn bifragment_at(
    src: &dyn ReadOnlySource,
    sig: &Sig,
    st: u64,
    block: u64,
    force: bool,
) -> Option<Bifrag> {
    let jpeg_kind = sig.sizer == Sizer::Jpeg;
    if !jpeg_kind && sig.sizer != Sizer::Mp3 {
        return None;
    }
    let max = sig.max.min(src.size() - st);
    let mut fail = st;
    {
        let c = Cache::with_block(src, 8192);
        let r = if jpeg_kind {
            jpeg_walk(&c, st, max, None, &mut fail)
        } else {
            mp3_walk(&c, st, max, None, &mut fail)
        };
        if let Some(done) = &r {
            if !force {
                return None; // intact: not a fragmentation case
            }
            fail = st + done.size;
        }
        if fail <= st + block {
            return None;
        }
    }
    let abs_fail = fail;
    let top = abs_fail / block * block;
    let window_end = (abs_fail + (256 << 20)).min(src.size());
    // Likely cut points: the first fragment usually ends right where another file begins, so block
    // starts holding a known header come first (lowest first); then the last blocks before the failure.
    let mut splits: Vec<u64> = vec![];
    let mut b = (st / block + 1) * block;
    while b <= top && splits.len() < 8 {
        if let Ok(h) = src.read_vec(b, 64) {
            if SIGS
                .iter()
                .any(|g| g.header.len() >= 3 && matches_at(g, &h, 0))
            {
                splits.push(b);
            }
        }
        b += block;
    }
    splits.extend(
        (0..3u64)
            .filter_map(|k| top.checked_sub(k * block))
            .filter(|&x| x > st),
    );
    splits.dedup();
    for split in splits {
        let f = split - st; // length of the first fragment
        let mut cand = (split + block).div_ceil(block) * block;
        while cand < window_end {
            if cand == split {
                cand += block;
                continue;
            }
            if !matches!(src.read_vec(cand, 16), Ok(v) if v.len() == 16 && v.iter().any(|&b| b != 0))
            {
                cand += block;
                continue;
            }
            let cc = Concat {
                inner: src,
                a: (st, f),
                b: (cand, src.size() - cand),
            };
            let c = Cache::with_block(&cc, 8192);
            let mut fl = 0;
            // JPEG: entropy data continues in the second piece, so resume right at the cut.
            // MP3: the straddling frame ends where the original walk first failed.
            let r = if jpeg_kind {
                jpeg_walk(&c, 0, max, Some(f), &mut fl)
            } else {
                mp3_walk(&c, 0, max, Some(abs_fail - st), &mut fl)
            };
            if let Some(done) = r {
                // the walk must have crossed into the second piece to count
                // A real file ends inside a block whose remainder is zero padding; random matches do not.
                let end_abs = cand + (done.size - f.min(done.size));
                let slack = (block - end_abs % block) % block;
                let padded = slack == 0
                    || src
                        .read_vec(end_abs, slack.min(512) as usize)
                        .map(|v| v.iter().all(|&b| b == 0))
                        .unwrap_or(true);
                if done.size > f && padded {
                    return Some(Bifrag {
                        first_len: f,
                        second_start: cand,
                        total: done.size,
                        ext: done.ext,
                    });
                }
            }
            cand += block;
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct CarveOptions {
    pub align: u64,
    pub start: u64,
    pub end: Option<u64>,
    /// Restrict to these extensions (None = all).
    pub only: Option<Vec<String>>,
    pub min_quality: u8,
}

impl Default for CarveOptions {
    fn default() -> Self {
        CarveOptions {
            align: 512,
            start: 0,
            end: None,
            only: None,
            min_quality: 0,
        }
    }
}

const WINDOW: usize = 8 << 20;
const OVERLAP: usize = 0x8100;

/// Scans the source; calls `found` for every file. Returns the offset reached (use as `start` to resume).
pub fn carve(
    src: &dyn ReadOnlySource,
    o: &CarveOptions,
    cancel: &AtomicBool,
    next_id: &mut u64,
    progress: &mut dyn FnMut(u64, u64),
    found: &mut dyn FnMut(FoundFile),
) -> Result<u64, RecoverError> {
    let end = o.end.unwrap_or(src.size()).min(src.size());
    let sigs: Vec<&Sig> = SIGS
        .iter()
        .filter(|s| o.only.as_ref().is_none_or(|l| l.iter().any(|x| x == s.ext)))
        .collect();
    let mut by_first: Vec<Vec<&Sig>> = vec![vec![]; 256];
    for s in &sigs {
        by_first[s.header[0] as usize].push(s);
    }
    let mut pos = o.start.div_ceil(o.align) * o.align;
    let mut win: Vec<u8> = vec![];
    let mut win_start = u64::MAX;
    let mut consumed: Vec<(u64, u64)> = vec![]; // second fragments already attributed to a file
    while pos < end {
        if let Some(&(_, e)) = consumed.iter().find(|&&(a, e)| pos >= a && pos < e) {
            pos = e.div_ceil(o.align) * o.align;
            continue;
        }
        if cancel.load(Ordering::Relaxed) {
            return Ok(pos);
        }
        if win_start == u64::MAX
            || pos < win_start
            || pos + OVERLAP as u64 > win_start + win.len() as u64
                && win_start + (win.len() as u64) < src.size()
        {
            let n = (WINDOW + OVERLAP).min((src.size() - pos) as usize);
            win = vec![0u8; n];
            let mut got = 0;
            while got < n {
                match src.read_at(pos + got as u64, &mut win[got..]) {
                    Ok(0) | Err(_) => break,
                    Ok(k) => got += k,
                }
            }
            win.truncate(got);
            win_start = pos;
        }
        let i = (pos - win_start) as usize;
        if i >= win.len() {
            break;
        }
        let mut hit: Option<(Carved, &Sig)> = None;
        // signatures with a fixed offset > 0 are checked on the raw sector
        for s in sigs.iter().filter(|s| s.off > 0) {
            if matches_at(s, &win, i) {
                // the file starts at `pos` for tar/iso; for mp4 `ftyp` is 4 bytes in, still `pos`
                if let Some(c) = size_of(src, s, pos, o.align) {
                    hit = Some((c, s));
                    break;
                }
            }
        }
        if hit.is_none() {
            for s in &by_first[win[i] as usize] {
                if s.off == 0 && matches_at(s, &win, i) {
                    if let Some(c) = size_of(src, s, pos, o.align) {
                        hit = Some((c, s));
                        break;
                    }
                }
            }
        }
        let mut frag: Option<(Bifrag, &Sig)> = None;
        if hit.is_none() {
            for s in by_first[win[i] as usize].iter().filter(|s| {
                s.off == 0 && matches!(s.sizer, Sizer::Jpeg | Sizer::Mp3) && matches_at(s, &win, i)
            }) {
                if let Some(b) = bifragment(src, s, pos, o.align, false) {
                    frag = Some((b, s));
                    break;
                }
            }
        }
        if let Some((c, s)) = &hit {
            // An MP3 whose end is followed by non-zero bytes inside the same block was probably cut
            // short by a fragment boundary: try to reassemble before accepting it.
            if s.sizer == Sizer::Mp3 {
                let end = pos + c.size;
                let slack = (4096 - end % 4096) % 4096;
                let tail_zero = slack == 0
                    || src
                        .read_vec(end, (slack as usize).min(256))
                        .map(|v| v.iter().all(|&b| b == 0))
                        .unwrap_or(true);
                if !tail_zero {
                    if let Some(b) = bifragment(src, s, pos, o.align, true) {
                        frag = Some((b, s));
                    }
                }
            }
        }
        if let Some((b, s)) = frag {
            *next_id += 1;
            found(FoundFile {
                id: *next_id,
                origin: Origin::Carve,
                name: format!("f{pos:012x}.{}", b.ext),
                path: String::new(),
                kind: b.ext.clone(),
                size: b.total,
                modified_unix: None,
                deleted: false,
                extents: vec![
                    Extent {
                        offset: pos,
                        len: b.first_len,
                    },
                    Extent {
                        offset: b.second_start,
                        len: b.total - b.first_len,
                    },
                ],
                inline_data: None,
                quality: 60,
                note: format!("{} (reassembled from 2 fragments)", s.name),
            });
            consumed.push((b.second_start, b.second_start + b.total - b.first_len));
            pos = (pos + b.first_len).div_ceil(o.align) * o.align;
            continue;
        }
        if let Some((c, s)) = hit {
            if c.quality >= o.min_quality {
                *next_id += 1;
                found(FoundFile {
                    id: *next_id,
                    origin: Origin::Carve,
                    name: format!("f{pos:012x}.{}", c.ext),
                    path: String::new(),
                    kind: c.ext.clone(),
                    size: c.size,
                    modified_unix: None,
                    deleted: false,
                    extents: vec![Extent {
                        offset: pos,
                        len: c.size,
                    }],
                    inline_data: None,
                    quality: c.quality,
                    note: s.name.to_string(),
                });
            }
            pos = (pos + c.size).div_ceil(o.align) * o.align;
        } else {
            pos += o.align;
        }
        if pos % (64 << 20) < o.align {
            progress(pos, end);
        }
    }
    progress(end, end);
    Ok(end)
}
