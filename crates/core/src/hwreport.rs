//! Per-model hardware report: what a drive is, what it can do (TRIM / ATA Secure Erase / NVMe Sanitize), how healthy it is
//! and what is still *unvalidated*. JSON for machines, Markdown for people. Built only from read-only probes.
use crate::device::DeviceInfo;
use crate::health::Health;
use crate::profile::Profile;
use crate::wipe::hw::HwCapabilities;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// File-name stem unique per model + unit, without leaking the full serial number.
pub fn stem(dev: &DeviceInfo) -> String {
    let model: String = dev
        .model
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let tag = hex::encode(
        &Sha256::digest(
            format!(
                "{}|{}|{}",
                dev.model,
                dev.serial.clone().unwrap_or_default(),
                dev.size_bytes
            )
            .as_bytes(),
        )[..4],
    );
    format!(
        "hw-{}-{tag}",
        if model.is_empty() {
            "unknown".into()
        } else {
            model
        }
    )
}

pub fn build(
    dev: &DeviceInfo,
    profile: &Profile,
    caps: &HwCapabilities,
    health: &Health,
    generated_unix: u64,
) -> Value {
    let cap = |c: &crate::wipe::hw::Capability| json!({ "supported": c.supported, "reason": c.reason, "validated_on_hardware": false });
    json!({
        "report": "voidforge-hardware-report",
        "version": 1,
        "generated_unix": generated_unix,
        "device": {
            "model": dev.model,
            "serial_tail": dev.serial.as_ref().map(|s| s.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<String>()),
            "size_bytes": dev.size_bytes,
            "bus": dev.bus,
            "rotational": dev.rotational,
            "removable": dev.removable,
        },
        "profile": { "kind": profile.kind, "tags": profile.tags, "recommended_wipe": profile.recommended_wipe, "recommended_hw": profile.recommended_hw, "discouraged_wipe": profile.discouraged_wipe },
        "capabilities": {
            "trim_discard": cap(&caps.discard),
            "ata_secure_erase": cap(&caps.ata_secure_erase),
            "ata_enhanced_erase": cap(&caps.ata_enhanced_erase),
            "nvme_format": cap(&caps.nvme_format),
            "nvme_sanitize_block": cap(&caps.nvme_sanitize_block),
            "nvme_sanitize_crypto": cap(&caps.nvme_sanitize_crypto),
        },
        "health": health,
        "notes": [
            "Capabilities are what the drive and OS advertise. `validated_on_hardware` stays false until a destructive erase was run on this model and read back as zeros.",
            "Run `voidforge hw-erase` on a disposable unit of this model, then verify it with the Verify screen, to promote a capability to validated."
        ],
    })
}

pub fn markdown(v: &Value) -> String {
    let mut m = String::new();
    let d = &v["device"];
    m += &format!(
        "# Hardware report: {}\n\n",
        d["model"].as_str().unwrap_or("?")
    );
    m += &format!(
        "- Kind: **{}** ({})\n",
        v["profile"]["kind"].as_str().unwrap_or("?"),
        v["profile"]["tags"]
            .as_array()
            .map(|t| t
                .iter()
                .filter_map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join(", "))
            .unwrap_or_default()
    );
    m += &format!(
        "- Size: {} bytes, bus: {}, serial: …{}\n",
        d["size_bytes"],
        d["bus"].as_str().unwrap_or("?"),
        d["serial_tail"].as_str().unwrap_or("n/a")
    );
    m += &format!(
        "- Recommended software wipe: `{}`",
        v["profile"]["recommended_wipe"].as_str().unwrap_or("zero")
    );
    if let Some(h) = v["profile"]["recommended_hw"].as_str() {
        m += &format!(", preferred firmware erase: `{h}`");
    }
    m += "\n\n## Capabilities\n\n| Capability | Supported | Validated on hardware | Detail |\n|---|:-:|:-:|---|\n";
    if let Some(c) = v["capabilities"].as_object() {
        for (k, x) in c {
            m += &format!(
                "| {k} | {} | {} | {} |\n",
                if x["supported"] == true { "yes" } else { "no" },
                if x["validated_on_hardware"] == true {
                    "yes"
                } else {
                    "no"
                },
                x["reason"].as_str().unwrap_or("")
            );
        }
    }
    let h = &v["health"];
    m += "\n## Health\n\n";
    if h["available"] == true {
        m += &format!(
            "- Verdict: **{}** (source: {})\n",
            h["overall"].as_str().unwrap_or("?"),
            h["source"].as_str().unwrap_or("?")
        );
        for (label, key) in [
            ("Temperature °C", "temperature_c"),
            ("Power-on hours", "power_on_hours"),
            ("Wear %", "wear_percent"),
            ("Spare %", "spare_percent"),
            ("Reallocated sectors", "reallocated_sectors"),
            ("Pending sectors", "pending_sectors"),
            ("Media errors", "media_errors"),
        ] {
            if !h[key].is_null() {
                m += &format!("- {label}: {}\n", h[key]);
            }
        }
    } else {
        m += &format!(
            "Not available: {}\n",
            h["reason"].as_str().unwrap_or("unknown")
        );
    }
    m += "\n## Notes\n\n";
    for n in v["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str())
    {
        m += &format!("- {n}\n");
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::Bus;

    fn dev() -> DeviceInfo {
        DeviceInfo {
            id: "DISK-1".into(),
            path: "/dev/nvme0n1".into(),
            model: "Samsung SSD 980 PRO".into(),
            serial: Some("S6B0NX0R123456".into()),
            size_bytes: 1_000_204_886_016,
            bus: Bus::Nvme,
            rotational: Some(false),
            removable: false,
            partitions: vec![],
            os_system_flag: false,
        }
    }

    #[test]
    fn report_has_model_capabilities_health_and_never_the_full_serial() {
        let d = dev();
        let caps = crate::wipe::hw::capabilities(&d);
        let h = crate::health::parse_smartctl(
            r#"{"smart_status":{"passed":true},"temperature":{"current":40}}"#,
        );
        let j = build(&d, &crate::profile::profile(&d), &caps, &h, 1);
        assert_eq!(j["profile"]["kind"], "nvme");
        assert_eq!(j["device"]["serial_tail"], "3456");
        assert!(!j.to_string().contains("S6B0NX0R123456"));
        assert_eq!(
            j["capabilities"]["nvme_sanitize_block"]["validated_on_hardware"],
            false
        );
        let md = markdown(&j);
        assert!(
            md.contains("Samsung SSD 980 PRO")
                && md.contains("## Capabilities")
                && md.contains("Verdict")
        );
        assert!(stem(&d).starts_with("hw-Samsung-SSD-980-PRO-"));
    }
}
