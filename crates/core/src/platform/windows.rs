use super::CommandRunner;
use crate::device::*;
use serde::{Deserialize, Deserializer};

/// PowerShell script that emits the JSON parsed below.
pub const ENUM_SCRIPT: &str = include_str!("../../../../scripts/windows/enum.ps1");

const GPT_EFI: &str = "{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}";

fn one_or_many<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum V<T> {
        Many(Vec<T>),
        One(T),
        Null,
    }
    Ok(match V::<T>::deserialize(d)? {
        V::Many(v) => v,
        V::One(x) => vec![x],
        V::Null => vec![],
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WinPart {
    index: u32,
    offset: Option<u64>,
    size: Option<u64>,
    #[serde(rename = "Type")]
    kind: Option<String>,
    gpt_type: Option<String>,
    #[serde(default)]
    is_boot: bool,
    drive_letter: Option<String>,
    file_system: Option<String>,
    label: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WinDisk {
    number: u32,
    friendly_name: Option<String>,
    serial_number: Option<String>,
    size: Option<u64>,
    bus_type: Option<String>,
    #[serde(default)]
    is_boot: bool,
    #[serde(default)]
    is_system: bool,
    media_type: Option<String>,
    #[serde(default, deserialize_with = "one_or_many")]
    partitions: Vec<WinPart>,
}

pub fn parse_windows(json: &str) -> Result<Vec<DeviceInfo>, DeviceError> {
    let t = json.trim();
    if t.is_empty() {
        return Ok(vec![]);
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Top {
        Many(Vec<WinDisk>),
        One(WinDisk),
    }
    let disks = match serde_json::from_str::<Top>(t)
        .map_err(|e| DeviceError::Enumeration(format!("powershell json: {e}")))?
    {
        Top::Many(v) => v,
        Top::One(d) => vec![d],
    };
    Ok(disks
        .into_iter()
        .map(|d| {
            let bus = match d
                .bus_type
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str()
            {
                "nvme" => Bus::Nvme,
                "usb" => Bus::Usb,
                "sata" | "ata" | "sas" | "scsi" => Bus::Sata,
                "virtual" | "filebackedvirtual" | "spaces" => Bus::Virtual,
                _ => Bus::Unknown,
            };
            let rotational = match d.media_type.as_deref() {
                Some("HDD") => Some(true),
                Some("SSD") | Some("SCM") => Some(false),
                _ => None,
            };
            DeviceInfo {
                id: format!("DISK-{}", d.number),
                path: format!(r"\\.\PHYSICALDRIVE{}", d.number),
                model: d.friendly_name.unwrap_or_default().trim().to_string(),
                serial: d
                    .serial_number
                    .map(|s| s.trim().trim_end_matches('.').to_string())
                    .filter(|s| !s.is_empty()),
                size_bytes: d.size.unwrap_or(0),
                bus,
                rotational,
                removable: bus == Bus::Usb,
                os_system_flag: d.is_boot || d.is_system,
                partitions: d
                    .partitions
                    .into_iter()
                    .map(|p| PartitionInfo {
                        index: p.index,
                        start_bytes: p.offset.unwrap_or(0),
                        size_bytes: p.size.unwrap_or(0),
                        fs: p.file_system,
                        label: p.label.filter(|l| !l.is_empty()),
                        mountpoints: p
                            .drive_letter
                            .filter(|l| !l.is_empty())
                            .map(|l| vec![format!(r"{l}:\")])
                            .unwrap_or_default(),
                        is_efi: p
                            .gpt_type
                            .as_deref()
                            .is_some_and(|g| g.eq_ignore_ascii_case(GPT_EFI))
                            || p.kind.as_deref() == Some("System"),
                        is_swap: false,
                        is_boot: p.is_boot,
                    })
                    .collect(),
            }
        })
        .collect())
}

pub struct WindowsProvider<R: CommandRunner> {
    runner: R,
}

impl<R: CommandRunner> WindowsProvider<R> {
    pub fn new(runner: R) -> Self {
        WindowsProvider { runner }
    }
}

impl<R: CommandRunner> DeviceProvider for WindowsProvider<R> {
    fn list(&self) -> Result<Vec<DeviceInfo>, DeviceError> {
        // Multi-line scripts do not work over stdin in PowerShell: use a private temp file + -File.
        let path = std::env::temp_dir().join(format!("voidforge-enum-{}.ps1", std::process::id()));
        std::fs::write(&path, ENUM_SCRIPT).map_err(|e| DeviceError::Enumeration(e.to_string()))?;
        let file = path.to_string_lossy().into_owned();
        let out = self.runner.run(
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                &file,
            ],
            None,
        );
        let _ = std::fs::remove_file(&path);
        parse_windows(&out?)
    }
}
