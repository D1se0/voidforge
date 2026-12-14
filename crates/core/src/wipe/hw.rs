//! Hardware-assisted erase: capability detection (pure parsers + sysfs) and command planning.
//! Real ATA Secure Erase / NVMe Sanitize cannot be exercised on virtual disks: they are
//! detected and planned here, and covered by `requires-hardware` tests.
use crate::device::DeviceInfo;
use crate::platform::CommandRunner;
use crate::safety::{Authorization, Mode, Operation};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Capability {
    pub supported: bool,
    pub reason: String,
}
impl Capability {
    fn yes(r: &str) -> Self {
        Capability {
            supported: true,
            reason: r.into(),
        }
    }
    fn no(r: &str) -> Self {
        Capability {
            supported: false,
            reason: r.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct HwCapabilities {
    pub discard: Capability,
    pub ata_secure_erase: Capability,
    pub ata_enhanced_erase: Capability,
    pub nvme_format: Capability,
    pub nvme_sanitize_block: Capability,
    pub nvme_sanitize_crypto: Capability,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum HwMethod {
    Discard,
    AtaSecureErase,
    AtaEnhancedErase,
    NvmeFormat,
    NvmeFormatCrypto,
    NvmeSanitizeBlock,
    NvmeSanitizeCrypto,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct AtaSecurity {
    pub supported: bool,
    pub enhanced: bool,
    pub frozen: bool,
    pub locked: bool,
}

/// Parses the "Security:" block of `hdparm -I`.
pub fn parse_hdparm_identify(text: &str) -> AtaSecurity {
    let mut s = AtaSecurity::default();
    let mut in_sec = false;
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with("Security:") {
            in_sec = true;
            continue;
        }
        if in_sec && !l.starts_with(char::is_whitespace) && !t.is_empty() {
            in_sec = false; // next top-level section
        }
        if !in_sec {
            continue;
        }
        let neg = t.starts_with("not");
        let body = t.trim_start_matches("not").trim();
        if body.starts_with("supported") && !body.contains(':') {
            s.supported = !neg;
        } else if body.starts_with("supported: enhanced erase") || t.contains("enhanced erase") {
            s.enhanced = !neg && t.contains("supported");
        } else if body.starts_with("frozen") {
            s.frozen = !neg;
        } else if body.starts_with("locked") {
            s.locked = !neg;
        }
    }
    s
}

/// Parses `nvme id-ctrl -o json`: (format supported, sanitize block, sanitize crypto, crypto-erase format).
pub fn parse_nvme_id_ctrl(json: &str) -> Option<(bool, bool, bool, bool)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let oacs = v.get("oacs")?.as_u64()?;
    let sanicap = v.get("sanicap").and_then(|x| x.as_u64()).unwrap_or(0);
    let fna = v.get("fna").and_then(|x| x.as_u64()).unwrap_or(0);
    Some((
        oacs & 0x2 != 0,
        sanicap & 0x2 != 0,
        sanicap & 0x1 != 0,
        fna & 0x4 != 0,
    ))
}

pub fn detect_linux(runner: &dyn CommandRunner, dev: &DeviceInfo, sysfs: &Path) -> HwCapabilities {
    let name = dev.path.rsplit('/').next().unwrap_or("");
    let discard = std::fs::read_to_string(sysfs.join(name).join("queue/discard_max_bytes"))
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|n| {
            if n > 0 {
                Capability::yes("device accepts discard/TRIM")
            } else {
                Capability::no("device does not advertise discard support")
            }
        })
        .unwrap_or_else(|| Capability::no("cannot read queue/discard_max_bytes"));
    let is_nvme = name.starts_with("nvme");
    let (mut ata, mut ata_e) = (
        Capability::no("not an ATA device"),
        Capability::no("not an ATA device"),
    );
    let (mut nf, mut nsb, mut nsc) = (
        Capability::no("not an NVMe device"),
        Capability::no("not an NVMe device"),
        Capability::no("not an NVMe device"),
    );
    if is_nvme {
        match runner
            .run("nvme", &["id-ctrl", &dev.path, "-o", "json"], None)
            .ok()
            .and_then(|o| parse_nvme_id_ctrl(&o))
        {
            Some((f, b, c, _)) => {
                nf = if f {
                    Capability::yes("Format NVM supported")
                } else {
                    Capability::no("controller lacks Format NVM")
                };
                nsb = if b {
                    Capability::yes("Sanitize block erase supported")
                } else {
                    Capability::no("controller lacks block-erase sanitize")
                };
                nsc = if c {
                    Capability::yes("Sanitize crypto erase supported")
                } else {
                    Capability::no("controller lacks crypto-erase sanitize")
                };
            }
            None => {
                let r = Capability::no("nvme-cli missing or controller did not answer id-ctrl");
                (nf, nsb, nsc) = (r.clone(), r.clone(), r);
            }
        }
    } else if matches!(
        dev.bus,
        crate::device::Bus::Sata | crate::device::Bus::Unknown
    ) {
        match runner.run("hdparm", &["-I", &dev.path], None) {
            Ok(o) => {
                let s = parse_hdparm_identify(&o);
                let gate = if !s.supported {
                    Some("drive does not support ATA Security")
                } else if s.frozen {
                    Some("drive is frozen (suspend/resume or hot-plug to unfreeze)")
                } else if s.locked {
                    Some("drive is locked")
                } else {
                    None
                };
                ata = gate
                    .map(Capability::no)
                    .unwrap_or_else(|| Capability::yes("ATA Secure Erase available"));
                ata_e = match gate {
                    Some(g) => Capability::no(g),
                    None if s.enhanced => Capability::yes("Enhanced Secure Erase available"),
                    None => Capability::no("enhanced erase not supported"),
                };
            }
            Err(_) => {
                ata = Capability::no("hdparm failed (virtual disk or missing tool)");
                ata_e = ata.clone();
            }
        }
    }
    HwCapabilities {
        discard,
        ata_secure_erase: ata,
        ata_enhanced_erase: ata_e,
        nvme_format: nf,
        nvme_sanitize_block: nsb,
        nvme_sanitize_crypto: nsc,
    }
}

/// Exact command lines (program, args) for a hardware method. Pure and testable.
pub fn plan(method: HwMethod, dev: &DeviceInfo) -> Vec<Vec<String>> {
    let p = dev.path.clone();
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    match method {
        HwMethod::Discard => vec![v(&["blkdiscard", "-f", &p])],
        HwMethod::AtaSecureErase => vec![
            v(&[
                "hdparm",
                "--user-master",
                "u",
                "--security-set-pass",
                "voidforge",
                &p,
            ]),
            v(&[
                "hdparm",
                "--user-master",
                "u",
                "--security-erase",
                "voidforge",
                &p,
            ]),
        ],
        HwMethod::AtaEnhancedErase => vec![
            v(&[
                "hdparm",
                "--user-master",
                "u",
                "--security-set-pass",
                "voidforge",
                &p,
            ]),
            v(&[
                "hdparm",
                "--user-master",
                "u",
                "--security-erase-enhanced",
                "voidforge",
                &p,
            ]),
        ],
        HwMethod::NvmeFormat => vec![v(&["nvme", "format", &p, "--ses=1"])],
        HwMethod::NvmeFormatCrypto => vec![v(&["nvme", "format", &p, "--ses=2"])],
        HwMethod::NvmeSanitizeBlock => vec![v(&["nvme", "sanitize", &p, "--sanact=2"])],
        HwMethod::NvmeSanitizeCrypto => vec![v(&["nvme", "sanitize", &p, "--sanact=4"])],
    }
}

fn capability_for(m: HwMethod, c: &HwCapabilities) -> &Capability {
    match m {
        HwMethod::Discard => &c.discard,
        HwMethod::AtaSecureErase => &c.ata_secure_erase,
        HwMethod::AtaEnhancedErase => &c.ata_enhanced_erase,
        HwMethod::NvmeFormat | HwMethod::NvmeFormatCrypto => &c.nvme_format,
        HwMethod::NvmeSanitizeBlock => &c.nvme_sanitize_block,
        HwMethod::NvmeSanitizeCrypto => &c.nvme_sanitize_crypto,
    }
}

/// Runs a hardware erase. Needs a Real wipe authorization for this very device and a supported capability.
pub fn run(
    runner: &dyn CommandRunner,
    auth: &Authorization,
    dev: &DeviceInfo,
    method: HwMethod,
    caps: &HwCapabilities,
) -> Result<Vec<String>, String> {
    if auth.operation != Operation::Wipe || auth.device_path != dev.path {
        return Err("authorization does not match this device/operation".into());
    }
    let cap = capability_for(method, caps);
    if !cap.supported {
        return Err(format!("{method:?} not available: {}", cap.reason));
    }
    let cmds = plan(method, dev);
    if auth.mode != Mode::Real {
        return Ok(cmds
            .iter()
            .map(|c| format!("[dry-run] {}", c.join(" ")))
            .collect());
    }
    let mut log = vec![];
    for c in &cmds {
        let args: Vec<&str> = c[1..].iter().map(String::as_str).collect();
        runner.run(&c[0], &args, None).map_err(|e| e.to_string())?;
        log.push(c.join(" "));
    }
    Ok(log)
}

/// Hardware-erase capabilities of `dev` on the OS this binary runs on (read-only probes).
pub fn capabilities(dev: &DeviceInfo) -> HwCapabilities {
    #[cfg(not(windows))]
    {
        detect_linux(&crate::platform::SystemRunner, dev, Path::new("/sys/block"))
    }
    #[cfg(windows)]
    {
        let _ = dev;
        let no = Capability::no(
            "hardware erase detection on Windows: use Clear-Disk / Optimize-Volume -ReTrim",
        );
        HwCapabilities {
            discard: no.clone(),
            ata_secure_erase: no.clone(),
            ata_enhanced_erase: no.clone(),
            nvme_format: no.clone(),
            nvme_sanitize_block: no.clone(),
            nvme_sanitize_crypto: no,
        }
    }
}
