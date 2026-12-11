//! Partition tables (GPT/MBR), filesystem detection and the search for lost partitions.
use super::source::ReadOnlySource;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PartInfo {
    pub index: u32,
    pub start: u64,
    pub size: u64,
    pub fs: String,
    /// "gpt", "mbr" or "signature" (found by scanning, no table entry)
    pub found_by: String,
}

fn le16(b: &[u8], o: usize) -> u64 {
    u16::from_le_bytes([b[o], b[o + 1]]) as u64
}
fn le32(b: &[u8], o: usize) -> u64 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as u64
}
fn le64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}
fn be32(b: &[u8], o: usize) -> u64 {
    u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as u64
}
fn be64(b: &[u8], o: usize) -> u64 {
    u64::from_be_bytes(b[o..o + 8].try_into().unwrap())
}

/// Recognises a filesystem whose first sector (or superblock) is at `base`. Returns (name, size in bytes if known).
pub fn detect_fs(src: &dyn ReadOnlySource, base: u64) -> Option<(String, u64)> {
    let b = src.read_vec(base, 4096).ok()?;
    if b.len() < 2048 {
        return None;
    }
    // ext2/3/4: magic at 1024+56
    if b[1080] == 0x53
        && b[1081] == 0xEF
        && le32(&b, 1024 + 4) > 0
        && le32(&b, 1024 + 40) > 0
        && le32(&b, 1024 + 24) <= 6
        && le16(&b, 1024 + 58) <= 7
        && le16(&b, 1024 + 90) == 0
    {
        let bs = 1024u64 << le32(&b, 1024 + 24);
        let incompat = le32(&b, 1024 + 96);
        let compat = le32(&b, 1024 + 92);
        let mut blocks = le32(&b, 1024 + 4);
        if incompat & 0x80 != 0 {
            blocks |= le32(&b, 1024 + 336) << 32;
        }
        let fs = if incompat & 0x40 != 0 || incompat & 0x2000 != 0 {
            "ext4"
        } else if compat & 0x4 != 0 {
            "ext3"
        } else {
            "ext2"
        };
        return Some((fs.into(), blocks * bs));
    }
    if &b[3..11] == b"NTFS    " && b[510] == 0x55 && b[511] == 0xAA {
        let bps = le16(&b, 0x0B);
        return Some(("ntfs".into(), (le64(&b, 0x28) + 1) * bps));
    }
    if &b[3..11] == b"EXFAT   " && b[510] == 0x55 && b[511] == 0xAA {
        return Some(("exfat".into(), le64(&b, 0x48) << b[0x6C]));
    }
    if b[510] == 0x55 && b[511] == 0xAA && (&b[82..87] == b"FAT32" || &b[54..57] == b"FAT") {
        let bps = le16(&b, 0x0B);
        let spc = b[0x0D] as u64;
        if bps >= 512 && bps.is_power_of_two() && spc > 0 && spc.is_power_of_two() && b[0x10] > 0 {
            let total = if le16(&b, 0x13) != 0 {
                le16(&b, 0x13)
            } else {
                le32(&b, 0x20)
            };
            let fs = if &b[82..87] == b"FAT32" {
                "fat32"
            } else if &b[54..59] == b"FAT16" {
                "fat16"
            } else {
                "fat12"
            };
            return Some((fs.into(), total * bps));
        }
    }
    if &b[0..4] == b"XFSB" {
        return Some(("xfs".into(), be64(&b, 8) * be32(&b, 4)));
    }
    if let Ok(sb) = src.read_vec(base + 0x10000, 4096) {
        if sb.len() > 0x70 + 8 && &sb[0x40..0x48] == b"_BHRfS_M" {
            return Some(("btrfs".into(), le64(&sb, 0x70)));
        }
    }
    if b.len() >= 4096 && &b[4086..4096] == b"SWAPSPACE2" {
        return Some(("swap".into(), 0));
    }
    None
}

/// Reads the partition table. Empty if the source has none.
pub fn read_table(src: &dyn ReadOnlySource) -> Vec<PartInfo> {
    let Ok(h) = src.read_vec(0, 1024) else {
        return vec![];
    };
    if h.len() < 1024 {
        return vec![];
    }
    let mut out = vec![];
    if &h[512..520] == b"EFI PART" {
        let (entries_lba, n, esz) = (le64(&h, 512 + 72), le32(&h, 512 + 80), le32(&h, 512 + 84));
        if esz >= 128 && n <= 256 {
            if let Ok(t) = src.read_vec(entries_lba * 512, (n * esz) as usize) {
                for i in 0..n as usize {
                    let e = &t[i * esz as usize..(i + 1) * esz as usize];
                    if e[..16].iter().all(|&x| x == 0) {
                        continue;
                    }
                    let (first, last) = (le64(e, 32), le64(e, 40));
                    if last < first {
                        continue;
                    }
                    let start = first * 512;
                    let fs = detect_fs(src, start)
                        .map(|x| x.0)
                        .unwrap_or_else(|| "unknown".into());
                    out.push(PartInfo {
                        index: i as u32 + 1,
                        start,
                        size: (last - first + 1) * 512,
                        fs,
                        found_by: "gpt".into(),
                    });
                }
            }
        }
        return out;
    }
    if h[510] == 0x55 && h[511] == 0xAA {
        for i in 0..4 {
            let e = &h[446 + i * 16..462 + i * 16];
            let (ty, lba, n) = (e[4], le32(e, 8), le32(e, 12));
            if ty == 0 || n == 0 || ty == 0xEE || matches!(ty, 0x05 | 0x0F | 0x85) {
                continue;
            }
            let start = lba * 512;
            let fs = detect_fs(src, start)
                .map(|x| x.0)
                .unwrap_or_else(|| "unknown".into());
            out.push(PartInfo {
                index: i as u32 + 1,
                start,
                size: n * 512,
                fs,
                found_by: "mbr".into(),
            });
        }
    }
    out
}

/// Scans every sector for filesystem signatures and rebuilds a list of partitions.
pub fn scan_lost_partitions(
    src: &dyn ReadOnlySource,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Vec<PartInfo> {
    let total = src.size();
    let mut hits: Vec<PartInfo> = vec![];
    let mut pos = 0u64;
    while pos < total {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let want = (8 << 20).min((total - pos) as usize);
        let Ok(win) = src.read_vec(pos, want + 0x20000) else {
            break;
        };
        let mut s = 0usize;
        while s < want {
            let at = pos + s as u64;
            // cheap pre-filters before the full (4 KiB + 64 KiB read) detector
            let b = &win[s..];
            let maybe_boot = b.len() > 512
                && b[510] == 0x55
                && b[511] == 0xAA
                && (&b[3..11] == b"NTFS    "
                    || &b[3..11] == b"EXFAT   "
                    || (b.len() > 90 && (&b[82..87] == b"FAT32" || &b[54..57] == b"FAT")));
            let maybe_ext = b.len() > 1082 && b[1080] == 0x53 && b[1081] == 0xEF;
            let maybe_xfs = b.len() > 4 && &b[0..4] == b"XFSB";
            let maybe_btrfs = b.len() > 0x10048 && &b[0x10040..0x10048] == b"_BHRfS_M";
            let maybe_swap = b.len() > 4096 && &b[4086..4096] == b"SWAPSPACE2";
            if maybe_boot || maybe_ext || maybe_xfs || maybe_btrfs || maybe_swap {
                if let Some((fs, size)) = detect_fs(src, at) {
                    hits.push(PartInfo {
                        index: 0,
                        start: at,
                        size,
                        fs,
                        found_by: "signature".into(),
                    });
                }
            }
            s += 512;
        }
        pos += want as u64;
        progress(pos, total);
    }
    // keep a hit only if it is not inside (or the NTFS end-of-volume backup of) one already accepted
    hits.sort_by_key(|h| h.start);
    let mut out: Vec<PartInfo> = vec![];
    for h in hits {
        if h.fs == "swap" && h.start % 4096 != 0 {
            continue;
        }
        let inside = out
            .iter()
            .any(|p| h.start >= p.start && h.start < p.start + p.size.max(512));
        let ntfs_backup = out
            .iter()
            .any(|p| p.fs == "ntfs" && h.start == p.start + p.size - 512);
        if !inside && !ntfs_backup {
            out.push(h);
        }
    }
    for (i, p) in out.iter_mut().enumerate() {
        p.index = i as u32 + 1;
    }
    out
}

/// sfdisk script that would recreate the table (the tool never writes it to the source device).
pub fn sfdisk_script(parts: &[PartInfo], gpt: bool) -> String {
    let mut s = format!(
        "label: {}\nunit: sectors\n\n",
        if gpt { "gpt" } else { "dos" }
    );
    for p in parts {
        let ty = match (gpt, p.fs.as_str()) {
            (true, "swap") => "0657FD6D-A4AB-43C4-84E5-0933C84B4F4F",
            (true, "ext2" | "ext3" | "ext4" | "xfs" | "btrfs") => {
                "0FC63DAF-8483-4772-8E79-3D69D8477DE4"
            }
            (true, _) => "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7",
            (false, "swap") => "82",
            (false, "ext2" | "ext3" | "ext4" | "xfs" | "btrfs") => "83",
            (false, "ntfs" | "exfat") => "07",
            (false, "fat32") => "0c",
            (false, _) => "0e",
        };
        s += &format!(
            "start={}, size={}, type={ty}\n",
            p.start / 512,
            p.size.div_ceil(512)
        );
    }
    s
}
