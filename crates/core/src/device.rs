//! Device model and the provider abstraction (real, image-file and mock impls).
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Bus {
    Sata,
    Nvme,
    Usb,
    Virtual,
    Loop,
    Image,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PartitionInfo {
    pub index: u32,
    pub start_bytes: u64,
    pub size_bytes: u64,
    pub fs: Option<String>,
    pub label: Option<String>,
    pub mountpoints: Vec<String>,
    pub is_efi: bool,
    pub is_swap: bool,
    pub is_boot: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceInfo {
    /// Stable short identifier shown to the user, e.g. `DISK-2`.
    pub id: String,
    /// OS path, e.g. `/dev/sdb` or `\\.\PHYSICALDRIVE1`.
    pub path: String,
    pub model: String,
    pub serial: Option<String>,
    pub size_bytes: u64,
    pub bus: Bus,
    pub rotational: Option<bool>,
    pub removable: bool,
    pub partitions: Vec<PartitionInfo>,
    /// OS-reported "this is the boot/system disk" flag (Windows IsBoot/IsSystem).
    pub os_system_flag: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum ProtectionReason {
    OsSystemFlag,
    SystemMount(String),
    EfiPartition(u32),
    BootPartition(u32),
    SwapActive(u32),
    InUse(String),
}

const CRITICAL_MOUNTS: &[&str] = &["/", "/boot", "/boot/efi", "/efi", "/usr", "/var", "/etc"];

fn is_critical_mount(mp: &str) -> bool {
    let m = mp.trim();
    if CRITICAL_MOUNTS.contains(&m) {
        return true;
    }
    // Windows system drive (C:\ or C:)
    let u = m.to_ascii_uppercase();
    u == "C:" || u == "C:\\" || u == "C:/"
}

impl DeviceInfo {
    /// Every reason this device must be considered protected. Empty = free to use.
    pub fn protection_reasons(&self) -> Vec<ProtectionReason> {
        let mut r = Vec::new();
        if self.os_system_flag {
            r.push(ProtectionReason::OsSystemFlag);
        }
        for p in &self.partitions {
            if p.is_efi {
                r.push(ProtectionReason::EfiPartition(p.index));
            }
            if p.is_boot {
                r.push(ProtectionReason::BootPartition(p.index));
            }
            if p.is_swap {
                r.push(ProtectionReason::SwapActive(p.index));
            }
            for mp in p.mountpoints.iter().filter(|m| !m.trim().is_empty()) {
                if is_critical_mount(mp) {
                    r.push(ProtectionReason::SystemMount(mp.clone()));
                } else {
                    r.push(ProtectionReason::InUse(mp.clone()));
                }
            }
        }
        r
    }

    /// True when the ONLY thing protecting the device is ordinary mounts that may be unmounted.
    pub fn releasable(&self) -> bool {
        let r = self.protection_reasons();
        !r.is_empty() && r.iter().all(|x| matches!(x, ProtectionReason::InUse(_)))
    }

    /// Copy of this device as it would look after its ordinary mounts are released.
    pub fn without_mounts(&self) -> DeviceInfo {
        let mut d = self.clone();
        if d.releasable() {
            d.partitions.iter_mut().for_each(|p| p.mountpoints.clear());
        }
        d
    }

    pub fn is_protected(&self) -> bool {
        !self.protection_reasons().is_empty()
    }

    /// Strings the user may type to confirm this device: its id and the last 4 chars of the serial.
    pub fn confirmation_tokens(&self) -> Vec<String> {
        let mut t = vec![self.id.to_ascii_uppercase()];
        if let Some(s) = &self.serial {
            let s: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            if s.len() >= 4 {
                t.push(s[s.len() - 4..].to_ascii_uppercase());
            }
        }
        t
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DeviceError {
    #[error("device not found: {0}")]
    NotFound(String),
    #[error("enumeration failed: {0}")]
    Enumeration(String),
}

/// Source of devices. Implemented by OS backends (phase 2) and by [`crate::mock::MockProvider`].
pub trait DeviceProvider {
    fn list(&self) -> Result<Vec<DeviceInfo>, DeviceError>;
    fn get(&self, id_or_path: &str) -> Result<DeviceInfo, DeviceError> {
        self.list()?
            .into_iter()
            .find(|d| d.id.eq_ignore_ascii_case(id_or_path) || d.path == id_or_path)
            .ok_or_else(|| DeviceError::NotFound(id_or_path.to_string()))
    }
}
