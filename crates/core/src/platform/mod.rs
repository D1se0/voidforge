//! OS backends. Parsers are pure functions (tested with real captured fixtures);
//! only `CommandRunner` touches the system.
pub mod linux;
pub mod windows;

use crate::device::{DeviceError, DeviceProvider};
use std::io::Write;
use std::process::{Command, Stdio};

pub trait CommandRunner {
    fn run(&self, program: &str, args: &[&str], stdin: Option<&str>)
        -> Result<String, DeviceError>;
}

pub struct SystemRunner;

impl CommandRunner for SystemRunner {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        stdin: Option<&str>,
    ) -> Result<String, DeviceError> {
        let err = |e: String| DeviceError::Enumeration(format!("{program}: {e}"));
        let mut child = Command::new(program)
            .args(args)
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| err(e.to_string()))?;
        if let (Some(s), Some(mut si)) = (stdin, child.stdin.take()) {
            si.write_all(s.as_bytes()).map_err(|e| err(e.to_string()))?;
        }
        let out = child.wait_with_output().map_err(|e| err(e.to_string()))?;
        if !out.status.success() {
            return Err(err(String::from_utf8_lossy(&out.stderr).trim().to_string()));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

/// Provider for the OS this binary was compiled for.
pub fn system_provider() -> Box<dyn DeviceProvider> {
    #[cfg(windows)]
    {
        Box::new(windows::WindowsProvider::new(SystemRunner))
    }
    #[cfg(not(windows))]
    {
        {
            static IDS: std::sync::OnceLock<linux::SharedIds> = std::sync::OnceLock::new();
            Box::new(linux::LinuxProvider::with_ids(
                SystemRunner,
                IDS.get_or_init(Default::default).clone(),
            ))
        }
    }
}

use crate::device::DeviceInfo;
use crate::safety::{Authorization, Mode, Operation};

/// Releases ordinary mounts of a device so it can be written raw. Needs a Real wipe/format authorization
/// computed for the device *as if released*; refuses anything protected beyond plain mounts.
/// Linux: `umount`. Windows: `Clear-Disk` (drops the partition table; the disk is about to be wiped anyway).
pub fn release_device(
    runner: &dyn CommandRunner,
    auth: &Authorization,
    dev: &DeviceInfo,
) -> Result<Vec<String>, DeviceError> {
    let err = |m: &str| DeviceError::Enumeration(m.to_string());
    if !matches!(
        auth.operation,
        Operation::Wipe | Operation::Format | Operation::Partition
    ) || auth.device_path != dev.path
    {
        return Err(err("authorization does not match device"));
    }
    if !dev.releasable() {
        return Err(err("device has protections other than ordinary mounts"));
    }
    let mut cmds: Vec<String> = vec![];
    if let Some(n) = dev
        .path
        .to_ascii_uppercase()
        .strip_prefix(r"\\.\PHYSICALDRIVE")
    {
        let n: u32 = n.parse().map_err(|_| err("bad drive number"))?;
        cmds.push(format!(
            "Clear-Disk -Number {n} -RemoveData -RemoveOEM -Confirm:$false"
        ));
        if auth.mode == Mode::Real {
            runner.run(
                "powershell",
                &["-NoProfile", "-NonInteractive", "-Command", &cmds[0]],
                None,
            )?;
        }
    } else {
        for p in &dev.partitions {
            for mp in p.mountpoints.iter().filter(|m| !m.trim().is_empty()) {
                cmds.push(format!("umount {mp}"));
                if auth.mode == Mode::Real {
                    runner.run("umount", &[mp.as_str()], None)?;
                }
            }
        }
    }
    Ok(cmds)
}
