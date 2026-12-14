//! Disk classification (HDD / SSD / NVMe / USB flash ...) and the advice that follows from it.
//!
//! Pure functions over [`DeviceInfo`]: no I/O, fully testable. Advice is expressed as stable *codes* (the GUI and CLI
//! translate them) so the engine never hard-codes prose for one language.
use crate::device::{Bus, DeviceInfo};
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DiskKind {
    Hdd,
    Ssd,
    Nvme,
    UsbFlash,
    UsbHdd,
    SdCard,
    Virtual,
    FileBacked,
    Unknown,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Good,
    Info,
    Warn,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Advice {
    pub level: Level,
    /// Stable code, e.g. `ssd_overwrite_unreliable`.
    pub code: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Profile {
    pub kind: DiskKind,
    /// Short labels for the UI chips, e.g. `["SSD", "TRIM", "wear-levelled"]`.
    pub tags: Vec<&'static str>,
    /// Software wipe method best suited to this medium (selectable in the wizard).
    pub recommended_wipe: &'static str,
    /// Firmware-level erase worth preferring when the drive supports it (`voidforge hw-erase --method ...`).
    pub recommended_hw: Option<&'static str>,
    /// Methods that waste time or wear on this medium.
    pub discouraged_wipe: Vec<&'static str>,
    pub wipe: Vec<Advice>,
    pub format: Vec<Advice>,
    pub recover: Vec<Advice>,
}

pub fn classify(d: &DeviceInfo) -> DiskKind {
    let name = d.path.rsplit(['/', '\\']).next().unwrap_or("");
    match d.bus {
        Bus::Loop | Bus::Image => return DiskKind::FileBacked,
        Bus::Virtual => return DiskKind::Virtual,
        Bus::Nvme => return DiskKind::Nvme,
        _ => {}
    }
    if name.starts_with("nvme") {
        return DiskKind::Nvme;
    }
    if name.starts_with("mmcblk") {
        return DiskKind::SdCard;
    }
    let model = d.model.to_ascii_lowercase();
    if model.contains("sd card") || model.contains("sdhc") || model.contains("microsd") {
        return DiskKind::SdCard;
    }
    match (d.bus, d.rotational) {
        (Bus::Usb, Some(true)) => DiskKind::UsbHdd,
        (Bus::Usb, _) => DiskKind::UsbFlash,
        (_, Some(true)) => DiskKind::Hdd,
        (_, Some(false)) => DiskKind::Ssd,
        _ => DiskKind::Unknown,
    }
}

fn a(level: Level, code: &'static str) -> Advice {
    Advice { level, code }
}

pub fn profile(d: &DeviceInfo) -> Profile {
    use DiskKind::*;
    use Level::*;
    let kind = classify(d);
    let mut tags: Vec<&'static str> = vec![];
    if d.removable {
        tags.push("removable");
    }
    type Rec<'a> = (
        &'a str,
        Option<&'a str>,
        Vec<&'a str>,
        Vec<Advice>,
        Vec<Advice>,
        Vec<Advice>,
    );
    let (recommended_wipe, recommended_hw, discouraged, wipe, format, recover): Rec = match kind {
        Hdd => {
            tags.extend(["HDD", "magnetic"]);
            (
                "zero",
                None,
                vec![],
                vec![
                    a(Good, "hdd_overwrite_effective"),
                    a(Info, "hdd_single_pass_enough"),
                    a(Info, "hdd_slow_large"),
                ],
                vec![a(Info, "hdd_full_format_checks_surface")],
                vec![a(Good, "hdd_recover_good")],
            )
        }
        Ssd => {
            tags.extend(["SSD", "flash", "TRIM", "wear-levelling"]);
            (
                "zero",
                Some("ata"),
                vec!["gutmann", "dod", "dod-ece", "schneier", "hmg-enhanced"],
                vec![
                    a(Warn, "ssd_overwrite_unreliable"),
                    a(Good, "ssd_prefer_secure_erase"),
                    a(Info, "ssd_multipass_wears"),
                    a(Info, "ssd_verify_after"),
                ],
                vec![a(Info, "ssd_quick_format_trim")],
                vec![a(Warn, "ssd_trim_kills_recovery")],
            )
        }
        Nvme => {
            tags.extend(["NVMe", "flash", "TRIM", "wear-levelling"]);
            (
                "zero",
                Some("nvme-sanitize-block"),
                vec!["gutmann", "dod", "dod-ece", "schneier", "hmg-enhanced"],
                vec![
                    a(Warn, "ssd_overwrite_unreliable"),
                    a(Good, "nvme_prefer_sanitize"),
                    a(Info, "ssd_multipass_wears"),
                    a(Info, "ssd_verify_after"),
                ],
                vec![a(Info, "ssd_quick_format_trim")],
                vec![a(Warn, "ssd_trim_kills_recovery")],
            )
        }
        UsbFlash => {
            tags.extend(["USB", "flash", "wear-levelling"]);
            (
                "zero",
                None,
                vec!["gutmann", "dod-ece", "schneier"],
                vec![
                    a(Warn, "flash_overwrite_unreliable"),
                    a(Info, "flash_two_passes_verify"),
                    a(Info, "flash_destroy_if_sensitive"),
                ],
                vec![a(Info, "flash_quick_format_ok")],
                vec![a(Good, "flash_recover_often_possible")],
            )
        }
        UsbHdd => {
            tags.extend(["USB", "HDD", "magnetic"]);
            (
                "zero",
                None,
                vec![],
                vec![
                    a(Good, "hdd_overwrite_effective"),
                    a(Info, "usb_slow_bridge"),
                ],
                vec![a(Info, "hdd_full_format_checks_surface")],
                vec![a(Good, "hdd_recover_good")],
            )
        }
        SdCard => {
            tags.extend(["SD", "flash", "wear-levelling"]);
            (
                "zero",
                None,
                vec!["gutmann", "dod-ece", "schneier"],
                vec![
                    a(Warn, "flash_overwrite_unreliable"),
                    a(Info, "flash_two_passes_verify"),
                ],
                vec![a(Info, "flash_quick_format_ok")],
                vec![a(Good, "flash_recover_often_possible")],
            )
        }
        Virtual => {
            tags.extend(["virtual"]);
            (
                "zero",
                None,
                vec!["gutmann", "dod", "dod-ece", "schneier", "hmg-enhanced"],
                vec![
                    a(Info, "virtual_thin_provisioned"),
                    a(Info, "virtual_one_pass_enough"),
                ],
                vec![],
                vec![a(Good, "hdd_recover_good")],
            )
        }
        FileBacked => {
            tags.extend(["image file"]);
            (
                "zero",
                None,
                vec!["gutmann", "dod", "dod-ece", "schneier", "hmg-enhanced"],
                vec![a(Warn, "file_backed_host_copy")],
                vec![],
                vec![a(Good, "hdd_recover_good")],
            )
        }
        Unknown => {
            tags.extend(["unknown type"]);
            (
                "zero",
                None,
                vec![],
                vec![a(Info, "unknown_type")],
                vec![],
                vec![],
            )
        }
    };
    if d.bus == Bus::Sata {
        tags.push("SATA");
    }
    Profile {
        kind,
        tags,
        recommended_wipe,
        recommended_hw,
        discouraged_wipe: discouraged,
        wipe,
        format,
        recover,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(path: &str, bus: Bus, rota: Option<bool>, removable: bool, model: &str) -> DeviceInfo {
        DeviceInfo {
            id: "DISK-9".into(),
            path: path.into(),
            model: model.into(),
            serial: None,
            size_bytes: 1 << 30,
            bus,
            rotational: rota,
            removable,
            partitions: vec![],
            os_system_flag: false,
        }
    }

    #[test]
    fn classifies_every_medium() {
        assert_eq!(
            classify(&d("/dev/sda", Bus::Sata, Some(true), false, "WDC WD10")),
            DiskKind::Hdd
        );
        assert_eq!(
            classify(&d(
                "/dev/sda",
                Bus::Sata,
                Some(false),
                false,
                "Samsung SSD 860"
            )),
            DiskKind::Ssd
        );
        assert_eq!(
            classify(&d(
                "/dev/nvme0n1",
                Bus::Nvme,
                Some(false),
                false,
                "WD Black"
            )),
            DiskKind::Nvme
        );
        assert_eq!(
            classify(&d("/dev/nvme0n1", Bus::Unknown, None, false, "x")),
            DiskKind::Nvme
        );
        assert_eq!(
            classify(&d("/dev/sdc", Bus::Usb, Some(false), true, "Flash Disk")),
            DiskKind::UsbFlash
        );
        assert_eq!(
            classify(&d("/dev/sdc", Bus::Usb, Some(true), false, "My Passport")),
            DiskKind::UsbHdd
        );
        assert_eq!(
            classify(&d("/dev/mmcblk0", Bus::Unknown, Some(false), true, "")),
            DiskKind::SdCard
        );
        assert_eq!(
            classify(&d(
                "/dev/sdb",
                Bus::Virtual,
                Some(true),
                false,
                "VMware Virtual"
            )),
            DiskKind::Virtual
        );
        assert_eq!(
            classify(&d("/dev/loop3", Bus::Loop, None, false, "")),
            DiskKind::FileBacked
        );
        assert_eq!(
            classify(&d("\\\\.\\PHYSICALDRIVE1", Bus::Sata, None, false, "x")),
            DiskKind::Unknown
        );
    }

    #[test]
    fn solid_state_media_get_the_overwrite_warning_and_hardware_erase_preference() {
        let p = profile(&d("/dev/nvme0n1", Bus::Nvme, Some(false), false, "x"));
        assert_eq!(p.recommended_hw, Some("nvme-sanitize-block"));
        assert!(p
            .wipe
            .iter()
            .any(|a| a.code == "ssd_overwrite_unreliable" && a.level == Level::Warn));
        assert!(p.discouraged_wipe.contains(&"gutmann"));
        assert!(p.tags.contains(&"NVMe") && p.tags.contains(&"TRIM"));
        assert!(p
            .recover
            .iter()
            .any(|a| a.code == "ssd_trim_kills_recovery"));
    }

    #[test]
    fn hdd_is_fine_with_plain_overwrite() {
        let p = profile(&d("/dev/sda", Bus::Sata, Some(true), false, "x"));
        assert_eq!(p.recommended_wipe, "zero");
        assert!(p.discouraged_wipe.is_empty());
        assert!(p
            .wipe
            .iter()
            .any(|a| a.code == "hdd_overwrite_effective" && a.level == Level::Good));
        assert!(p.tags.contains(&"HDD") && p.tags.contains(&"SATA"));
    }
}
