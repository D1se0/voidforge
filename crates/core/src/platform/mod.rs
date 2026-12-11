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
        Box::new(linux::LinuxProvider::new(SystemRunner))
    }
}
