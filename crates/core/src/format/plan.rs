//! The format plan: table type + partitions, resolved to 1 MiB-aligned byte ranges.
use serde::{Deserialize, Serialize};

pub const MIB: u64 = 1 << 20;
pub const GPT_TAIL: u64 = MIB; // room for the backup GPT, kept aligned
pub const MBR_LIMIT: u64 = (1u64 << 32) * 512; // 2 TiB addressable by MBR

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TableKind {
    Gpt,
    Mbr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fs {
    Ext4,
    Ext3,
    Xfs,
    Btrfs,
    Ntfs,
    Exfat,
    Fat32,
    Fat16,
    Swap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    Linux,
    Windows,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartSpec {
    pub fs: Fs,
    /// Size in MiB; `None` = all remaining space (only allowed for the last partition).
    pub size_mib: Option<u64>,
    pub label: Option<String>,
    /// Cluster / block size in KiB (power of two); `None` = tool default.
    pub cluster_kib: Option<u32>,
    /// MBR: active flag. GPT + FAT32: EFI System Partition.
    pub boot: bool,
}

impl PartSpec {
    pub fn new(fs: Fs, size_mib: Option<u64>, label: Option<&str>) -> Self {
        PartSpec {
            fs,
            size_mib,
            label: label.map(String::from),
            cluster_kib: None,
            boot: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatPlan {
    pub table: TableKind,
    pub partitions: Vec<PartSpec>,
    /// `false` = full format: the whole device is zero-filled before partitioning.
    pub quick: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Resolved {
    pub index: u32,
    pub start_bytes: u64,
    pub size_bytes: u64,
    pub spec: PartSpec,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FormatError {
    #[error("invalid plan: {0}")]
    Invalid(String),
    #[error("{fs:?} is not supported on {os}")]
    Unsupported { fs: Fs, os: &'static str },
    #[error("not authorized: {0}")]
    NotAuthorized(String),
    #[error("command `{cmd}` failed: {stderr}")]
    Tool { cmd: String, stderr: String },
    #[error("verification failed: {0}")]
    Verification(String),
}

fn inv<T>(m: impl Into<String>) -> Result<T, FormatError> {
    Err(FormatError::Invalid(m.into()))
}

impl Fs {
    pub fn parse(s: &str) -> Result<Fs, FormatError> {
        Ok(match s.trim().to_ascii_lowercase().as_str() {
            "ext4" => Fs::Ext4,
            "ext3" => Fs::Ext3,
            "xfs" => Fs::Xfs,
            "btrfs" => Fs::Btrfs,
            "ntfs" => Fs::Ntfs,
            "exfat" => Fs::Exfat,
            "fat32" | "vfat" => Fs::Fat32,
            "fat16" | "fat" => Fs::Fat16,
            "swap" => Fs::Swap,
            o => return inv(format!("unknown filesystem '{o}'")),
        })
    }
    pub fn min_mib(self) -> u64 {
        match self {
            Fs::Xfs => 300,
            Fs::Btrfs => 128,
            Fs::Fat32 => 64,
            Fs::Fat16 | Fs::Ntfs | Fs::Exfat | Fs::Ext4 | Fs::Ext3 => 16,
            Fs::Swap => 8,
        }
    }
    pub fn max_mib(self) -> Option<u64> {
        (self == Fs::Fat16).then_some(4096)
    }
    pub fn max_label(self) -> usize {
        match self {
            Fs::Ext4 | Fs::Ext3 => 16,
            Fs::Xfs => 12,
            Fs::Btrfs => 255,
            Fs::Ntfs => 128,
            Fs::Exfat => 11,
            Fs::Fat32 | Fs::Fat16 => 11,
            Fs::Swap => 15,
        }
    }
    /// Allowed cluster/block sizes in KiB.
    fn cluster_ok(self, k: u32) -> bool {
        let p2 = k.is_power_of_two();
        match self {
            Fs::Ext4 | Fs::Ext3 => matches!(k, 1 | 2 | 4),
            Fs::Xfs => p2 && (1..=64).contains(&k),
            Fs::Ntfs => p2 && (1..=64).contains(&k),
            Fs::Exfat => p2 && (1..=1024).contains(&k),
            Fs::Fat32 | Fs::Fat16 => p2 && (1..=64).contains(&k),
            Fs::Btrfs | Fs::Swap => false,
        }
    }
    pub fn supported_on(self, os: TargetOs) -> bool {
        match os {
            TargetOs::Linux => true,
            TargetOs::Windows => matches!(self, Fs::Ntfs | Fs::Exfat | Fs::Fat32 | Fs::Fat16),
        }
    }
}

/// Labels are restricted on purpose: letters, digits, space, `_`, `-`, `.`. No shell/PowerShell metacharacters can get through.
pub fn valid_label(l: &str) -> bool {
    !l.is_empty()
        && !l.starts_with(['-', ' '])
        && !l.ends_with(' ')
        && l.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.'))
}

impl FormatPlan {
    pub fn new(table: TableKind, partitions: Vec<PartSpec>) -> Self {
        FormatPlan {
            table,
            partitions,
            quick: true,
        }
    }

    /// Resolves to aligned byte ranges, validating every rule. This is the only place that decides geometry.
    pub fn resolve(&self, disk_bytes: u64, os: TargetOs) -> Result<Vec<Resolved>, FormatError> {
        let n = self.partitions.len();
        if self.table == TableKind::Mbr && n > 4 {
            return inv("MBR supports at most 4 primary partitions");
        }
        let end = match self.table {
            TableKind::Gpt => disk_bytes.saturating_sub(GPT_TAIL) / MIB * MIB,
            TableKind::Mbr => disk_bytes / MIB * MIB,
        };
        let mut cursor = MIB;
        let mut out = vec![];
        for (i, p) in self.partitions.iter().enumerate() {
            if !p.fs.supported_on(os) {
                return Err(FormatError::Unsupported {
                    fs: p.fs,
                    os: if os == TargetOs::Windows {
                        "Windows"
                    } else {
                        "Linux"
                    },
                });
            }
            if let Some(l) = &p.label {
                if !valid_label(l) {
                    return inv(format!(
                        "invalid label '{l}' (allowed: letters, digits, space, _ - .)"
                    ));
                }
                if l.chars().count() > p.fs.max_label() {
                    return inv(format!(
                        "label '{l}' longer than {} characters for {:?}",
                        p.fs.max_label(),
                        p.fs
                    ));
                }
            }
            if let Some(k) = p.cluster_kib {
                if !p.fs.cluster_ok(k) {
                    return inv(format!(
                        "cluster/block size {k} KiB not valid for {:?}",
                        p.fs
                    ));
                }
            }
            if p.boot
                && !matches!(
                    (self.table, p.fs),
                    (TableKind::Mbr, _) | (TableKind::Gpt, Fs::Fat32)
                )
            {
                return inv("boot flag on GPT is only valid for a FAT32 EFI System Partition");
            }
            let size = match p.size_mib {
                Some(0) => return inv("partition size must be > 0"),
                Some(m) => m * MIB,
                None => {
                    if i + 1 != n {
                        return inv("only the last partition may use the remaining space");
                    }
                    if end < cursor {
                        return inv("no space left for the last partition");
                    }
                    end - cursor
                }
            };
            if cursor + size > end {
                return inv(format!(
                    "partition {} does not fit: needs {} MiB, only {} MiB left",
                    i + 1,
                    size / MIB,
                    end.saturating_sub(cursor) / MIB
                ));
            }
            if size / MIB < p.fs.min_mib() {
                return inv(format!(
                    "{:?} needs at least {} MiB (partition {} has {} MiB)",
                    p.fs,
                    p.fs.min_mib(),
                    i + 1,
                    size / MIB
                ));
            }
            if let Some(max) = p.fs.max_mib() {
                if size / MIB > max {
                    return inv(format!("{:?} supports at most {} MiB", p.fs, max));
                }
            }
            if os == TargetOs::Windows && p.fs == Fs::Fat32 && size > 32 * 1024 * MIB {
                return inv("Windows cannot format FAT32 volumes larger than 32 GiB");
            }
            if self.table == TableKind::Mbr && cursor + size > MBR_LIMIT {
                return inv("MBR cannot address beyond 2 TiB; use GPT");
            }
            out.push(Resolved {
                index: i as u32 + 1,
                start_bytes: cursor,
                size_bytes: size,
                spec: p.clone(),
            });
            cursor += size;
        }
        Ok(out)
    }

    // ---- editor operations (used by the visual partition editor) ----
    pub fn add(&mut self, spec: PartSpec) {
        self.partitions.push(spec);
    }
    pub fn remove(&mut self, index: usize) -> Result<PartSpec, FormatError> {
        if index >= self.partitions.len() {
            return inv("no such partition");
        }
        Ok(self.partitions.remove(index))
    }
    pub fn resize(&mut self, index: usize, size_mib: Option<u64>) -> Result<(), FormatError> {
        self.partitions
            .get_mut(index)
            .ok_or_else(|| FormatError::Invalid("no such partition".into()))?
            .size_mib = size_mib;
        Ok(())
    }
}

pub fn template(name: &str) -> Option<FormatPlan> {
    let mk = |t, fs, label: &str, boot| {
        let mut p = PartSpec::new(fs, None, Some(label));
        p.boot = boot;
        FormatPlan::new(t, vec![p])
    };
    Some(match name {
        "usb-universal" => mk(TableKind::Gpt, Fs::Exfat, "USB", false),
        "linux-disk" => mk(TableKind::Gpt, Fs::Ext4, "linux", false),
        "windows-disk" => mk(TableKind::Gpt, Fs::Ntfs, "Windows", false),
        "bootable-usb" => mk(TableKind::Mbr, Fs::Fat32, "BOOT", true),
        _ => return None,
    })
}

/// Parses `fs:size[:label][:boot][:cluster=N]`, size = MiB or `rest`.
pub fn parse_part(s: &str) -> Result<PartSpec, FormatError> {
    let mut it = s.split(':');
    let fs = Fs::parse(it.next().unwrap_or(""))?;
    let size = match it.next() {
        Some("rest") | Some("") | None => None,
        Some(n) => Some(
            n.parse::<u64>()
                .map_err(|_| FormatError::Invalid(format!("bad size '{n}'")))?,
        ),
    };
    let mut p = PartSpec::new(fs, size, None);
    for t in it {
        if t == "boot" {
            p.boot = true;
        } else if let Some(k) = t.strip_prefix("cluster=") {
            p.cluster_kib = Some(
                k.parse()
                    .map_err(|_| FormatError::Invalid(format!("bad cluster '{k}'")))?,
            );
        } else if !t.is_empty() {
            p.label = Some(t.to_string());
        }
    }
    Ok(p)
}
