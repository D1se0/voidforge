//! Drive health (SMART / NVMe health log). Read-only.
//!
//! Linux (and Windows when installed): `smartctl -j -a` (smartmontools) handles ATA SMART, NVMe health logs and USB
//! bridges. Windows fallback: the Storage reliability counters. Parsers are pure functions over captured output.
use crate::device::{Bus, DeviceInfo};
use serde::Serialize;
use serde_json::Value;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Overall {
    Ok,
    Warning,
    Failing,
    Unknown,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Attribute {
    pub id: u32,
    pub name: String,
    pub value: Option<u32>,
    pub worst: Option<u32>,
    pub threshold: Option<u32>,
    pub raw: String,
    /// value has fallen to / below its failure threshold
    pub failing: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Health {
    pub available: bool,
    /// `smartctl`, `windows-storage` or `none`
    pub source: &'static str,
    /// Why nothing could be read (virtual disk, tool missing, no permission...).
    pub reason: Option<String>,
    pub overall: Overall,
    /// Stable codes of what made the verdict worse than `ok` (`pending_sectors`, `wear_high`, ...).
    pub findings: Vec<&'static str>,
    pub temperature_c: Option<i64>,
    pub power_on_hours: Option<u64>,
    pub power_cycles: Option<u64>,
    /// 0..100, how much of the rated endurance is used (NVMe percentage_used / Windows Wear).
    pub wear_percent: Option<u64>,
    pub spare_percent: Option<u64>,
    pub media_errors: Option<u64>,
    pub reallocated_sectors: Option<u64>,
    pub pending_sectors: Option<u64>,
    pub unsafe_shutdowns: Option<u64>,
    pub bytes_written: Option<u64>,
    pub attributes: Vec<Attribute>,
}

impl Health {
    pub fn unavailable(source: &'static str, reason: impl Into<String>) -> Health {
        Health {
            available: false,
            source,
            reason: Some(reason.into()),
            overall: Overall::Unknown,
            findings: vec![],
            temperature_c: None,
            power_on_hours: None,
            power_cycles: None,
            wear_percent: None,
            spare_percent: None,
            media_errors: None,
            reallocated_sectors: None,
            pending_sectors: None,
            unsafe_shutdowns: None,
            bytes_written: None,
            attributes: vec![],
        }
    }

    fn judge(&mut self, smart_passed: Option<bool>, spare_threshold: Option<u64>, critical: u64) {
        let mut worst = Overall::Ok;
        let mut up = |o: Overall, code: &'static str, f: &mut Vec<&'static str>| {
            f.push(code);
            if matches!(
                (worst, o),
                (Overall::Ok, _) | (Overall::Warning, Overall::Failing)
            ) {
                worst = o;
            }
        };
        let mut f = vec![];
        if smart_passed == Some(false) {
            up(Overall::Failing, "smart_failed", &mut f);
        }
        if critical != 0 {
            up(Overall::Failing, "critical_warning", &mut f);
        }
        if self.attributes.iter().any(|a| a.failing) {
            up(Overall::Failing, "attribute_failing", &mut f);
        }
        if self.pending_sectors.unwrap_or(0) > 0 {
            up(Overall::Warning, "pending_sectors", &mut f);
        }
        if self.reallocated_sectors.unwrap_or(0) > 0 {
            up(Overall::Warning, "reallocated_sectors", &mut f);
        }
        if self.media_errors.unwrap_or(0) > 0 {
            up(Overall::Warning, "media_errors", &mut f);
        }
        if self.wear_percent.unwrap_or(0) >= 90 {
            up(Overall::Warning, "wear_high", &mut f);
        }
        if let (Some(s), Some(t)) = (self.spare_percent, spare_threshold) {
            if s <= t {
                up(Overall::Failing, "spare_low", &mut f);
            }
        }
        if self.temperature_c.unwrap_or(0) >= 70 {
            up(Overall::Warning, "too_hot", &mut f);
        }
        self.findings = f;
        self.overall = if smart_passed.is_none()
            && self.findings.is_empty()
            && self.attributes.is_empty()
            && self.wear_percent.is_none()
            && self.media_errors.is_none()
        {
            Overall::Unknown
        } else {
            worst
        };
    }
}

fn u(v: &Value, path: &[&str]) -> Option<u64> {
    path.iter()
        .try_fold(v, |c, k| c.get(*k))
        .and_then(|x| x.as_u64())
}

/// Parses `smartctl -j -a` output.
pub fn parse_smartctl(json: &str) -> Health {
    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return Health::unavailable("smartctl", "smartctl did not return JSON");
    };
    let msg = v["smartctl"]["messages"]
        .as_array()
        .and_then(|m| m.iter().find_map(|x| x["string"].as_str()))
        .unwrap_or("")
        .to_string();
    let passed = v["smart_status"]["passed"].as_bool();
    let nvme = v.get("nvme_smart_health_information_log");
    let ata = v["ata_smart_attributes"]["table"].as_array();
    if passed.is_none() && nvme.is_none() && ata.is_none() {
        let why = if v["smart_support"]["available"].as_bool() == Some(false) {
            "this drive does not expose SMART (virtual disk, some USB bridges or RAID)".to_string()
        } else if !msg.is_empty() {
            msg
        } else {
            "no SMART data returned".into()
        };
        return Health::unavailable("smartctl", why);
    }
    let mut h = Health::unavailable("smartctl", "");
    h.available = true;
    h.reason = None;
    h.temperature_c = v["temperature"]["current"].as_i64();
    h.power_on_hours = u(&v, &["power_on_time", "hours"]);
    h.power_cycles = u(&v, &["power_cycle_count"]);
    let (mut spare_thr, mut critical) = (None, 0);
    if let Some(n) = nvme {
        h.temperature_c = h.temperature_c.or_else(|| n["temperature"].as_i64());
        h.power_on_hours = h.power_on_hours.or_else(|| n["power_on_hours"].as_u64());
        h.power_cycles = h.power_cycles.or_else(|| n["power_cycles"].as_u64());
        h.wear_percent = n["percentage_used"].as_u64();
        h.spare_percent = n["available_spare"].as_u64();
        spare_thr = n["available_spare_threshold"].as_u64();
        h.media_errors = n["media_errors"].as_u64();
        h.unsafe_shutdowns = n["unsafe_shutdowns"].as_u64();
        critical = n["critical_warning"].as_u64().unwrap_or(0);
        // NVMe "data units" are thousands of 512-byte blocks
        h.bytes_written = n["data_units_written"]
            .as_u64()
            .map(|x| x.saturating_mul(512_000));
    }
    if let Some(t) = ata {
        for a in t {
            let id = a["id"].as_u64().unwrap_or(0) as u32;
            let raw = a["raw"]["value"].as_u64();
            let (val, thr) = (
                a["value"].as_u64().map(|x| x as u32),
                a["thresh"].as_u64().map(|x| x as u32),
            );
            match id {
                5 => h.reallocated_sectors = raw,
                197 => h.pending_sectors = raw,
                // normalised "life left" attributes of SSDs (100 = new)
                177 | 231 | 233 if h.wear_percent.is_none() => {
                    h.wear_percent = val.map(|x| 100u64.saturating_sub(x as u64))
                }
                174 => h.unsafe_shutdowns = raw,
                _ => {}
            }
            h.attributes.push(Attribute {
                id,
                name: a["name"].as_str().unwrap_or("").to_string(),
                value: val,
                worst: a["worst"].as_u64().map(|x| x as u32),
                threshold: thr,
                raw: a["raw"]["string"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| raw.map(|r| r.to_string()).unwrap_or_default()),
                failing: matches!((val, thr), (Some(v), Some(t)) if t > 0 && v <= t),
            });
        }
    }
    h.judge(passed, spare_thr, critical);
    h
}

/// Parses `Get-PhysicalDisk | Get-StorageReliabilityCounter` merged into one JSON object by our PowerShell snippet.
pub fn parse_windows_storage(json: &str) -> Health {
    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return Health::unavailable("windows-storage", "PowerShell did not return JSON");
    };
    let health = v["HealthStatus"].as_str().unwrap_or("");
    let wear = v["Wear"].as_u64();
    let temp = v["Temperature"].as_i64().filter(|t| *t > 0);
    let poh = v["PowerOnHours"].as_u64();
    if health.is_empty() && wear.is_none() && temp.is_none() && poh.is_none() {
        return Health::unavailable(
            "windows-storage",
            "Windows exposes no reliability counters for this disk (virtual disk or controller)",
        );
    }
    let mut h = Health::unavailable("windows-storage", "");
    h.available = true;
    h.reason = None;
    h.temperature_c = temp;
    h.power_on_hours = poh;
    h.wear_percent = wear;
    let errs = v["ReadErrorsUncorrected"].as_u64().unwrap_or(0)
        + v["WriteErrorsUncorrected"].as_u64().unwrap_or(0);
    h.media_errors = Some(errs);
    let passed = match health {
        "Healthy" => Some(true),
        "Unhealthy" => Some(false),
        _ => None,
    };
    h.judge(passed, None, 0);
    if health == "Warning" && h.overall == Overall::Ok {
        h.overall = Overall::Warning;
        h.findings.push("os_reports_warning");
    }
    h
}

/// Runs a program and returns its stdout whatever the exit status is (smartctl encodes findings in the exit code).
fn run_lenient(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Collects the health of a physical drive. Never panics and never writes to the device.
pub fn collect(dev: &DeviceInfo) -> Health {
    if matches!(dev.bus, Bus::Loop | Bus::Image) {
        return Health::unavailable("none", "image / loop device: no physical drive behind it");
    }
    match run_lenient("smartctl", &["-j", "-a", &dev.path]) {
        Ok(o) => {
            let h = parse_smartctl(&o);
            if h.available || !cfg!(windows) {
                return h;
            }
        }
        Err(e) if !cfg!(windows) => {
            return Health::unavailable(
                "smartctl",
                format!(
                    "smartmontools is not installed ({e}); install the 'smartmontools' package"
                ),
            );
        }
        Err(_) => {}
    }
    #[cfg(windows)]
    {
        let n: String = dev
            .path
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if n.is_empty() {
            return Health::unavailable("windows-storage", "cannot derive the disk number");
        }
        let ps = format!(
            "$d=Get-PhysicalDisk | Where-Object DeviceId -eq {n}; if(-not $d){{'{{}}';exit}}; $r=$d | Get-StorageReliabilityCounter -ErrorAction SilentlyContinue; \
             [pscustomobject]@{{HealthStatus=[string]$d.HealthStatus;Temperature=$r.Temperature;Wear=$r.Wear;PowerOnHours=$r.PowerOnHours;\
             ReadErrorsUncorrected=$r.ReadErrorsUncorrected;WriteErrorsUncorrected=$r.WriteErrorsUncorrected}} | ConvertTo-Json -Compress"
        );
        match run_lenient("powershell", &["-NoProfile", "-Command", &ps]) {
            Ok(o) => parse_windows_storage(&o),
            Err(e) => Health::unavailable("windows-storage", e),
        }
    }
    #[cfg(not(windows))]
    Health::unavailable("smartctl", "unreachable")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ATA_OK: &str = r#"{"smart_status":{"passed":true},"temperature":{"current":31},"power_on_time":{"hours":4200},"power_cycle_count":88,
      "ata_smart_attributes":{"table":[
       {"id":5,"name":"Reallocated_Sector_Ct","value":100,"worst":100,"thresh":10,"raw":{"value":0,"string":"0"}},
       {"id":9,"name":"Power_On_Hours","value":99,"worst":99,"thresh":0,"raw":{"value":4200,"string":"4200"}},
       {"id":197,"name":"Current_Pending_Sector","value":100,"worst":100,"thresh":0,"raw":{"value":0,"string":"0"}},
       {"id":177,"name":"Wear_Leveling_Count","value":96,"worst":96,"thresh":0,"raw":{"value":120,"string":"120"}}]}}"#;
    const ATA_BAD: &str = r#"{"smart_status":{"passed":true},"temperature":{"current":44},
      "ata_smart_attributes":{"table":[
       {"id":5,"name":"Reallocated_Sector_Ct","value":88,"worst":88,"thresh":36,"raw":{"value":120,"string":"120"}},
       {"id":197,"name":"Current_Pending_Sector","value":100,"worst":100,"thresh":0,"raw":{"value":8,"string":"8"}}]}}"#;
    const ATA_FAIL: &str = r#"{"smart_status":{"passed":false},"ata_smart_attributes":{"table":[
       {"id":5,"name":"Reallocated_Sector_Ct","value":30,"worst":30,"thresh":36,"raw":{"value":4000,"string":"4000"}}]}}"#;
    const NVME: &str = r#"{"smart_status":{"passed":true},"temperature":{"current":38},"nvme_smart_health_information_log":{
       "critical_warning":0,"temperature":38,"available_spare":100,"available_spare_threshold":10,"percentage_used":3,
       "data_units_written":1000000,"power_cycles":120,"power_on_hours":900,"unsafe_shutdowns":4,"media_errors":0}}"#;
    const NVME_WORN: &str = r#"{"smart_status":{"passed":true},"nvme_smart_health_information_log":{
       "critical_warning":0,"temperature":52,"available_spare":8,"available_spare_threshold":10,"percentage_used":95,"media_errors":2}}"#;
    const NO_SMART: &str = r#"{"smartctl":{"messages":[{"string":"Smartctl open device: /dev/sdb failed: Permission denied","severity":"error"}]},"smart_support":{"available":false}}"#;

    #[test]
    fn healthy_ata_drive() {
        let h = parse_smartctl(ATA_OK);
        assert!(h.available);
        assert_eq!(h.overall, Overall::Ok);
        assert_eq!(
            (h.temperature_c, h.power_on_hours, h.power_cycles),
            (Some(31), Some(4200), Some(88))
        );
        assert_eq!(
            (h.reallocated_sectors, h.pending_sectors, h.wear_percent),
            (Some(0), Some(0), Some(4))
        );
        assert_eq!(h.attributes.len(), 4);
        assert!(h.findings.is_empty());
    }
    #[test]
    fn warnings_for_reallocated_and_pending_sectors_even_when_smart_passes() {
        let h = parse_smartctl(ATA_BAD);
        assert_eq!(h.overall, Overall::Warning);
        assert!(
            h.findings.contains(&"pending_sectors") && h.findings.contains(&"reallocated_sectors")
        );
    }
    #[test]
    fn failing_when_smart_says_so_or_an_attribute_hit_its_threshold() {
        let h = parse_smartctl(ATA_FAIL);
        assert_eq!(h.overall, Overall::Failing);
        assert!(h.findings.contains(&"smart_failed") && h.findings.contains(&"attribute_failing"));
    }
    #[test]
    fn nvme_log() {
        let h = parse_smartctl(NVME);
        assert_eq!(h.overall, Overall::Ok);
        assert_eq!(
            (h.wear_percent, h.spare_percent, h.unsafe_shutdowns),
            (Some(3), Some(100), Some(4))
        );
        assert_eq!(h.bytes_written, Some(512_000_000_000));
        let w = parse_smartctl(NVME_WORN);
        assert_eq!(w.overall, Overall::Failing, "spare below threshold");
        assert!(
            w.findings.contains(&"wear_high")
                && w.findings.contains(&"media_errors")
                && w.findings.contains(&"spare_low")
        );
    }
    #[test]
    fn unavailable_explains_why() {
        let h = parse_smartctl(NO_SMART);
        assert!(!h.available && h.overall == Overall::Unknown);
        assert!(h.reason.unwrap().contains("does not expose SMART"));
        assert!(!parse_smartctl("garbage").available);
    }
    #[test]
    fn windows_counters() {
        let h = parse_windows_storage(
            r#"{"HealthStatus":"Healthy","Temperature":35,"Wear":7,"PowerOnHours":1500,"ReadErrorsUncorrected":0,"WriteErrorsUncorrected":0}"#,
        );
        assert!(h.available && h.overall == Overall::Ok && h.wear_percent == Some(7));
        let w = parse_windows_storage(r#"{"HealthStatus":"Warning","Temperature":35}"#);
        assert_eq!(w.overall, Overall::Warning);
        let bad = parse_windows_storage(r#"{"HealthStatus":"Unhealthy"}"#);
        assert_eq!(bad.overall, Overall::Failing);
        assert!(!parse_windows_storage(r#"{"HealthStatus":""}"#).available);
    }
    #[test]
    fn loop_devices_have_no_health() {
        let d = DeviceInfo {
            id: "LOOP-0".into(),
            path: "/dev/loop0".into(),
            model: String::new(),
            serial: None,
            size_bytes: 1,
            bus: Bus::Loop,
            rotational: None,
            removable: false,
            partitions: vec![],
            os_system_flag: false,
        };
        assert!(!collect(&d).available);
    }
}
