//! Safety layer: every destructive operation MUST pass through [`Guard::authorize`].
//!
//! Order of checks: path sanitising -> system/in-use protection -> test whitelist ->
//! confirmation -> dry-run vs real. Read-only operations skip the destructive gates.
use crate::device::{DeviceInfo, ProtectionReason};

pub const ENV_ALLOW: &str = "VOIDFORGE_ALLOW_DESTRUCTIVE";
pub const ENV_TEST_DEVICES: &str = "VOIDFORGE_TEST_DEVICES";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Wipe,
    Format,
    Partition,
    Shred,
    /// Read-only: recovery scans, imaging.
    ReadOnly,
}

impl Operation {
    pub fn is_destructive(self) -> bool {
        !matches!(self, Operation::ReadOnly)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    Cli,
    Gui,
    Helper,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Nothing is written; actions are only logged.
    DryRun,
    Real,
    ReadOnly,
}

#[derive(Debug, Clone, Default)]
pub struct Confirmation {
    pub acknowledged: bool,
    pub typed_id: String,
}

#[derive(Debug, Clone)]
pub struct SafetyConfig {
    pub allow_destructive: bool,
    /// `Some(list)` = test mode: only these ids/paths are accepted.
    pub test_devices: Option<Vec<String>>,
    /// Engine-level override for system disks (`--i-know-what-im-doing`). Honoured for [`Caller::Cli`] only.
    pub override_system: bool,
    /// CLI only: skip typed confirmation (`--yes`).
    pub cli_assume_yes: bool,
}

impl SafetyConfig {
    pub fn from_env() -> Self {
        Self::from_values(
            std::env::var(ENV_ALLOW).ok().as_deref(),
            std::env::var(ENV_TEST_DEVICES).ok().as_deref(),
        )
    }

    pub fn from_values(allow: Option<&str>, test_devices: Option<&str>) -> Self {
        SafetyConfig {
            allow_destructive: allow.map(str::trim) == Some("1"),
            test_devices: test_devices.map(|s| {
                s.split(',')
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect()
            }),
            override_system: false,
            cli_assume_yes: false,
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SafetyError {
    #[error("invalid device path: {0}")]
    InvalidPath(String),
    #[error("device {id} is protected ({reasons:?}); refusing")]
    Protected { id: String, reasons: Vec<String> },
    #[error("device {0} is not in the test whitelist ({ENV_TEST_DEVICES})")]
    NotWhitelisted(String),
    #[error("confirmation required: acknowledge and type the device id or last 4 of the serial")]
    ConfirmationRequired,
    #[error("confirmation text does not match the device")]
    ConfirmationMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Authorization {
    pub mode: Mode,
    pub device_id: String,
    pub device_path: String,
    pub operation: Operation,
}

pub struct Guard {
    cfg: SafetyConfig,
}

/// Validates a device path (or image file) syntactically. No filesystem access.
pub fn validate_device_path(path: &str) -> Result<(), SafetyError> {
    let bad = || SafetyError::InvalidPath(path.chars().take(80).collect());
    if path.is_empty() || path.len() > 260 || path.chars().any(|c| c.is_control()) {
        return Err(bad());
    }
    if path.split(['/', '\\']).any(|s| s == "..") {
        return Err(bad());
    }
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    if let Some(rest) = path.strip_prefix("/dev/") {
        let ok = rest.strip_prefix("loop").is_some_and(digits)
            || rest.strip_prefix("nvme").is_some_and(|r| {
                r.split_once('n')
                    .is_some_and(|(a, b)| digits(a) && digits(b))
            })
            || rest.strip_prefix("mmcblk").is_some_and(digits)
            || ["sd", "vd", "xvd", "hd"].iter().any(|p| {
                rest.strip_prefix(p)
                    .is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_lowercase()))
            });
        return if ok { Ok(()) } else { Err(bad()) };
    }
    if let Some(rest) = path.to_ascii_uppercase().strip_prefix(r"\\.\PHYSICALDRIVE") {
        return if digits(rest) { Ok(()) } else { Err(bad()) };
    }
    // Image files: absolute path with a known image extension.
    let lower = path.to_ascii_lowercase();
    let abs = path.starts_with('/') || (path.len() > 3 && path.as_bytes()[1] == b':');
    if abs
        && [".img", ".raw", ".vhd", ".vhdx"]
            .iter()
            .any(|e| lower.ends_with(e))
    {
        return Ok(());
    }
    Err(bad())
}

impl Guard {
    pub fn new(cfg: SafetyConfig) -> Self {
        Guard { cfg }
    }

    pub fn authorize(
        &self,
        dev: &DeviceInfo,
        op: Operation,
        caller: Caller,
        confirmation: &Confirmation,
    ) -> Result<Authorization, SafetyError> {
        validate_device_path(&dev.path)?;
        let auth = |mode| Authorization {
            mode,
            device_id: dev.id.clone(),
            device_path: dev.path.clone(),
            operation: op,
        };
        if !op.is_destructive() {
            return Ok(auth(Mode::ReadOnly));
        }

        let reasons = dev.protection_reasons();
        if !reasons.is_empty() {
            // Only the CLI (a human at a terminal) may override; the GUI and the privileged helper never can.
            let can_override = self.cfg.override_system && caller == Caller::Cli;
            if !can_override {
                return Err(SafetyError::Protected {
                    id: dev.id.clone(),
                    reasons: reasons.iter().map(describe).collect(),
                });
            }
        }

        if let Some(list) = &self.cfg.test_devices {
            let listed = list
                .iter()
                .any(|w| w.eq_ignore_ascii_case(&dev.id) || *w == dev.path);
            if !listed {
                return Err(SafetyError::NotWhitelisted(dev.id.clone()));
            }
        }

        if !self.cfg.allow_destructive {
            return Ok(auth(Mode::DryRun));
        }

        let needs_confirmation = !(caller == Caller::Cli && self.cfg.cli_assume_yes);
        if needs_confirmation {
            if !confirmation.acknowledged {
                return Err(SafetyError::ConfirmationRequired);
            }
            let typed = confirmation.typed_id.trim().to_ascii_uppercase();
            if typed.is_empty() {
                return Err(SafetyError::ConfirmationRequired);
            }
            if !dev.confirmation_tokens().contains(&typed) {
                return Err(SafetyError::ConfirmationMismatch);
            }
        }
        Ok(auth(Mode::Real))
    }
}

fn describe(r: &ProtectionReason) -> String {
    format!("{r:?}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileAuthorization {
    pub mode: Mode,
    pub path: String,
}

const FORBIDDEN_ROOTS: &[&str] = &[
    "/", "/bin", "/boot", "/dev", "/etc", "/lib", "/lib64", "/proc", "/root", "/run", "/sbin",
    "/sys", "/usr", "/var", "/home",
];

fn norm(p: &str) -> String {
    let t = p.replace('\\', "/");
    let t = t.trim_end_matches('/');
    if t.is_empty() {
        "/".into()
    } else {
        t.to_string()
    }
}

impl Guard {
    /// Authorises shredding a file/folder or wiping free space under `path` (no device involved).
    /// Rejects control characters, `..`, system roots/dirs and (in test mode) anything outside the whitelist.
    pub fn authorize_path(&self, path: &str) -> Result<FileAuthorization, SafetyError> {
        let bad = || SafetyError::InvalidPath(path.chars().take(80).collect());
        if path.is_empty() || path.len() > 4096 || path.chars().any(|c| c.is_control()) {
            return Err(bad());
        }
        if path.split(['/', '\\']).any(|s| s == "..") {
            return Err(bad());
        }
        let n = norm(path);
        let low = n.to_ascii_lowercase();
        let abs = n.starts_with('/') || (n.len() >= 2 && n.as_bytes()[1] == b':');
        if !abs {
            return Err(bad());
        }
        let windows_root = low.len() <= 3 && low.as_bytes().get(1) == Some(&b':');
        let win_sys = low.starts_with("c:/windows")
            || low.starts_with("c:/program files")
            || low.starts_with("c:/users") && low.matches('/').count() <= 1;
        if FORBIDDEN_ROOTS.contains(&n.as_str()) || windows_root || win_sys {
            return Err(SafetyError::Protected {
                id: n,
                reasons: vec!["SystemPath".into()],
            });
        }
        if let Some(list) = &self.cfg.test_devices {
            let inside = list.iter().any(|w| {
                let w = norm(w);
                w.starts_with('/') && (n == w || n.starts_with(&format!("{w}/")))
            });
            if !inside {
                return Err(SafetyError::NotWhitelisted(n));
            }
        }
        let mode = if self.cfg.allow_destructive {
            Mode::Real
        } else {
            Mode::DryRun
        };
        Ok(FileAuthorization {
            mode,
            path: path.to_string(),
        })
    }
}
