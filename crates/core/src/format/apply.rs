//! Executes a plan through a [`CommandRunner`] after the safety layer has authorised it.
use super::linux::{self, Cmd};
use super::plan::*;
use super::windows;
use crate::device::DeviceInfo;
use crate::platform::CommandRunner;
use crate::safety::{Authorization, Mode, Operation};
use serde::Serialize;
use std::time::{Duration, Instant};

#[derive(Debug, Serialize)]
pub struct FormatReport {
    pub dry_run: bool,
    pub commands: Vec<String>,
    pub partitions: Vec<Resolved>,
    /// Empty = every partition matched the plan after formatting.
    pub mismatches: Vec<String>,
    pub verified: bool,
}

fn tool_err(c: &str, e: impl ToString) -> FormatError {
    FormatError::Tool {
        cmd: c.to_string(),
        stderr: e.to_string(),
    }
}

fn wait_nodes(paths: &[String], timeout: Duration) -> Result<(), FormatError> {
    let t = Instant::now();
    while paths.iter().any(|p| !std::path::Path::new(p).exists()) {
        if t.elapsed() > timeout {
            return Err(FormatError::Verification(format!(
                "partition nodes did not appear: {paths:?}"
            )));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// `pre_zero` runs only for a full format in Real mode (the caller zero-fills the whole device with the wipe engine).
#[allow(clippy::too_many_arguments)]
pub fn apply(
    runner: &dyn CommandRunner,
    auth: &Authorization,
    dev: &DeviceInfo,
    plan: &FormatPlan,
    os: TargetOs,
    wait_for_nodes: bool,
    pre_zero: &mut dyn FnMut() -> Result<(), String>,
) -> Result<FormatReport, FormatError> {
    if auth.operation != Operation::Format || auth.device_path != dev.path {
        return Err(FormatError::NotAuthorized(
            "authorization is not a format of this device".into(),
        ));
    }
    let parts = plan.resolve(dev.size_bytes, os)?;
    let real = auth.mode == Mode::Real;
    let mut report = FormatReport {
        dry_run: !real,
        commands: vec![],
        partitions: parts.clone(),
        mismatches: vec![],
        verified: false,
    };

    match os {
        TargetOs::Linux => {
            let cmds = linux::commands(&dev.path, plan, &parts);
            report.commands = cmds.iter().map(Cmd::display).collect();
            if !real {
                return Ok(report);
            }
            if !plan.quick {
                pre_zero().map_err(|e| tool_err("full-format zero fill", e))?;
            }
            for c in &cmds {
                let args: Vec<&str> = c.args.iter().map(String::as_str).collect();
                // The partition node (last arg of mkfs/mkswap) must exist before formatting it.
                if wait_for_nodes && (c.program.starts_with("mkfs") || c.program == "mkswap") {
                    wait_nodes(
                        &[c.args.last().cloned().unwrap_or_default()],
                        Duration::from_secs(10),
                    )?;
                }
                runner
                    .run(&c.program, &args, c.stdin.as_deref())
                    .map_err(|e| tool_err(&c.display(), e))?;
            }
            for p in &parts {
                let b = linux::blkid_args(&linux::part_path(&dev.path, p.index));
                let args: Vec<&str> = b.args.iter().map(String::as_str).collect();
                let out = runner
                    .run(&b.program, &args, None)
                    .map_err(|e| tool_err(&b.display(), e))?;
                report
                    .mismatches
                    .extend(linux::check_blkid(p, &linux::parse_blkid_export(&out)));
            }
        }
        TargetOs::Windows => {
            let n: u32 = dev
                .path
                .to_ascii_uppercase()
                .strip_prefix(r"\\.\PHYSICALDRIVE")
                .and_then(|x| x.parse().ok())
                .ok_or_else(|| FormatError::Invalid("not a PhysicalDrive path".into()))?;
            let script = windows::script(n, plan, &parts);
            report.commands = vec![format!("powershell -File <script>\n{script}")];
            if !real {
                return Ok(report);
            }
            if !plan.quick {
                pre_zero().map_err(|e| tool_err("full-format zero fill", e))?;
            }
            let path =
                std::env::temp_dir().join(format!("voidforge-format-{}.ps1", std::process::id()));
            std::fs::write(&path, &script).map_err(|e| tool_err("write script", e))?;
            let file = path.to_string_lossy().into_owned();
            let out = runner.run(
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
            let out = out.map_err(|e| tool_err("powershell format", e))?;
            report.mismatches = check_windows(&parts, &out);
        }
    }
    report.verified = report.mismatches.is_empty();
    Ok(report)
}

/// Compares the JSON printed by the Windows script with the plan.
pub fn check_windows(parts: &[Resolved], json: &str) -> Vec<String> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct W {
        #[serde(default)]
        offset: u64,
        #[serde(default)]
        size: u64,
        #[serde(default)]
        file_system: String,
        #[serde(default)]
        label: String,
        #[serde(default, rename = "Type")]
        kind: String,
    }
    let start = json.rfind('[').unwrap_or(0);
    let Ok(w) = serde_json::from_str::<Vec<W>>(json[start..].trim()) else {
        return vec![format!(
            "cannot parse Windows output: {}",
            json.chars().take(200).collect::<String>()
        )];
    };
    let w: Vec<&W> = w
        .iter()
        .filter(|x| x.kind != "Reserved" && x.kind != "System")
        .collect();
    let mut m = vec![];
    if w.len() != parts.len() {
        m.push(format!(
            "expected {} data partitions, found {}",
            parts.len(),
            w.len()
        ));
        return m;
    }
    for (p, a) in parts.iter().zip(w) {
        let exp = match p.spec.fs {
            Fs::Ntfs => "NTFS",
            Fs::Exfat => "exFAT",
            Fs::Fat32 => "FAT32",
            _ => "FAT",
        };
        if !a.file_system.eq_ignore_ascii_case(exp) {
            m.push(format!(
                "partition {}: fs '{}' != '{exp}'",
                p.index, a.file_system
            ));
        }
        if let Some(l) = &p.spec.label {
            if !a.label.eq_ignore_ascii_case(l) {
                m.push(format!(
                    "partition {}: label '{}' != '{l}'",
                    p.index, a.label
                ));
            }
        }
        if a.offset % MIB != 0 {
            m.push(format!(
                "partition {}: offset {} not 1 MiB aligned",
                p.index, a.offset
            ));
        }
        let _ = a.size;
    }
    m
}
