//! Linux command builders: sfdisk script + mkfs.* per filesystem, and blkid-based verification.
use super::plan::*;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmd {
    pub program: String,
    pub args: Vec<String>,
    pub stdin: Option<String>,
}

impl Cmd {
    pub fn display(&self) -> String {
        format!("{} {}", self.program, self.args.join(" "))
    }
}

fn cmd(p: &str, a: &[&str]) -> Cmd {
    Cmd {
        program: p.into(),
        args: a.iter().map(|s| s.to_string()).collect(),
        stdin: None,
    }
}

/// `/dev/sdb` + 1 -> `/dev/sdb1`; `/dev/nvme0n1`, `/dev/loop0`, `/dev/mmcblk0` + 1 -> `...p1`.
pub fn part_path(dev: &str, n: u32) -> String {
    if dev.chars().last().is_some_and(|c| c.is_ascii_digit()) {
        format!("{dev}p{n}")
    } else {
        format!("{dev}{n}")
    }
}

fn part_type(table: TableKind, p: &PartSpec) -> &'static str {
    match (table, p.fs) {
        (TableKind::Gpt, Fs::Swap) => "0657FD6D-A4AB-43C4-84E5-0933C84B4F4F",
        (TableKind::Gpt, Fs::Ext4 | Fs::Ext3 | Fs::Xfs | Fs::Btrfs) => {
            "0FC63DAF-8483-4772-8E79-3D69D8477DE4"
        }
        (TableKind::Gpt, Fs::Fat32) if p.boot => "C12A7328-F81F-11D2-BA4B-00A0C93EC93B",
        (TableKind::Gpt, _) => "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7",
        (TableKind::Mbr, Fs::Swap) => "82",
        (TableKind::Mbr, Fs::Ext4 | Fs::Ext3 | Fs::Xfs | Fs::Btrfs) => "83",
        (TableKind::Mbr, Fs::Ntfs | Fs::Exfat) => "07",
        (TableKind::Mbr, Fs::Fat32) => "0c",
        (TableKind::Mbr, Fs::Fat16) => "0e",
    }
}

/// sfdisk script (fed on stdin).
pub fn sfdisk_script(table: TableKind, parts: &[Resolved]) -> String {
    let mut s = format!(
        "label: {}\nunit: sectors\n\n",
        if table == TableKind::Gpt {
            "gpt"
        } else {
            "dos"
        }
    );
    for p in parts {
        s += &format!(
            "start={}, size={}, type={}",
            p.start_bytes / 512,
            p.size_bytes / 512,
            part_type(table, &p.spec)
        );
        if table == TableKind::Mbr && p.spec.boot {
            s += ", bootable";
        }
        if table == TableKind::Gpt {
            if let Some(l) = &p.spec.label {
                s += &format!(", name=\"{l}\"");
            }
        }
        s += "\n";
    }
    s
}

pub fn mkfs(dev: &str, p: &Resolved, quick: bool) -> Cmd {
    let path = part_path(dev, p.index);
    let label = p.spec.label.clone();
    let kib = p.spec.cluster_kib;
    let mut a: Vec<String> = vec![];
    let prog = match p.spec.fs {
        Fs::Ext4 | Fs::Ext3 => {
            a.extend(["-F".into(), "-q".into()]);
            if let Some(k) = kib {
                a.extend(["-b".into(), (k * 1024).to_string()]);
            }
            if let Some(l) = &label {
                a.extend(["-L".into(), l.clone()]);
            }
            if !quick {
                a.extend(["-E".into(), "lazy_itable_init=0,lazy_journal_init=0".into()]);
            }
            if p.spec.fs == Fs::Ext4 {
                "mkfs.ext4"
            } else {
                "mkfs.ext3"
            }
        }
        Fs::Xfs => {
            a.extend(["-f".into(), "-q".into()]);
            if let Some(k) = kib {
                a.extend(["-b".into(), format!("size={}", k * 1024)]);
            }
            if let Some(l) = &label {
                a.extend(["-L".into(), l.clone()]);
            }
            "mkfs.xfs"
        }
        Fs::Btrfs => {
            a.push("-f".into());
            if let Some(l) = &label {
                a.extend(["-L".into(), l.clone()]);
            }
            "mkfs.btrfs"
        }
        Fs::Ntfs => {
            a.push("-F".into());
            if quick {
                a.push("-Q".into());
            }
            if let Some(k) = kib {
                a.extend(["-c".into(), (k * 1024).to_string()]);
            }
            if let Some(l) = &label {
                a.extend(["-L".into(), l.clone()]);
            }
            "mkfs.ntfs"
        }
        Fs::Exfat => {
            if !quick {
                a.push("-f".into());
            }
            if let Some(k) = kib {
                a.extend(["-c".into(), (k * 1024).to_string()]);
            }
            if let Some(l) = &label {
                a.extend(["-L".into(), l.clone()]);
            }
            "mkfs.exfat"
        }
        Fs::Fat32 | Fs::Fat16 => {
            a.extend([
                "-F".into(),
                if p.spec.fs == Fs::Fat32 { "32" } else { "16" }.into(),
            ]);
            if let Some(k) = kib {
                a.extend(["-s".into(), (k * 2).to_string()]);
            }
            if let Some(l) = &label {
                a.extend(["-n".into(), l.to_ascii_uppercase()]);
            }
            "mkfs.vfat"
        }
        Fs::Swap => {
            if let Some(l) = &label {
                a.extend(["-L".into(), l.clone()]);
            }
            "mkswap"
        }
    };
    a.push(path);
    Cmd {
        program: prog.into(),
        args: a,
        stdin: None,
    }
}

/// Full command sequence after the (optional) full-format zero fill.
pub fn commands(dev: &str, plan: &FormatPlan, parts: &[Resolved]) -> Vec<Cmd> {
    let mut v = vec![];
    let mut s = cmd(
        "sfdisk",
        &[
            "--wipe",
            "always",
            "--wipe-partitions",
            "always",
            "--quiet",
            dev,
        ],
    );
    s.stdin = Some(sfdisk_script(plan.table, parts));
    v.push(s);
    v.push(cmd("udevadm", &["settle"]));
    for p in parts {
        v.push(mkfs(dev, p, plan.quick));
    }
    v
}

pub fn blkid_args(path: &str) -> Cmd {
    cmd("blkid", &["-p", "-o", "export", path])
}

pub fn parse_blkid_export(s: &str) -> BTreeMap<String, String> {
    s.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// Expected blkid TYPE / VERSION for a filesystem.
pub fn expected_blkid(fs: Fs) -> (&'static str, Option<&'static str>) {
    match fs {
        Fs::Ext4 => ("ext4", None),
        Fs::Ext3 => ("ext3", None),
        Fs::Xfs => ("xfs", None),
        Fs::Btrfs => ("btrfs", None),
        Fs::Ntfs => ("ntfs", None),
        Fs::Exfat => ("exfat", None),
        Fs::Fat32 => ("vfat", Some("FAT32")),
        Fs::Fat16 => ("vfat", Some("FAT16")),
        Fs::Swap => ("swap", None),
    }
}

/// Compares planned vs actual (blkid) for one partition; returns human-readable mismatches.
pub fn check_blkid(p: &Resolved, info: &BTreeMap<String, String>) -> Vec<String> {
    let mut m = vec![];
    let (ty, ver) = expected_blkid(p.spec.fs);
    if info.get("TYPE").map(String::as_str) != Some(ty) {
        m.push(format!(
            "partition {}: TYPE {:?} != {ty}",
            p.index,
            info.get("TYPE")
        ));
    }
    if let Some(v) = ver {
        if info.get("VERSION").map(String::as_str) != Some(v) {
            m.push(format!(
                "partition {}: VERSION {:?} != {v}",
                p.index,
                info.get("VERSION")
            ));
        }
    }
    if let Some(l) = &p.spec.label {
        let got = info.get("LABEL").cloned().unwrap_or_default();
        if !got.eq_ignore_ascii_case(l) {
            m.push(format!("partition {}: LABEL '{got}' != '{l}'", p.index));
        }
    }
    m
}
