use crate::wipe::engine::VerifyMode;
use crate::wipe::Method;
use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;
/// Longest accepted request line (bytes, newline excluded).
pub const MAX_LINE: usize = 64 * 1024;
pub const MAX_PATH: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Source {
    /// A block device by the id the helper itself listed (`DISK-1`, `LOOP-0`).
    Device { device_id: String },
    /// A raw image file (read-only use only).
    Image { path: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Wipe {
        device_id: String,
        /// `zero`, `random`, `dod`, `gutmann`, `pattern:AB`, ... (see `voidforge methods`)
        method: String,
        /// `none`, `last`, `every`, `sample:N`
        verify: String,
        #[serde(default)]
        block_size: Option<u64>,
        /// Unmount / take offline the volumes of the device first.
        #[serde(default)]
        release: bool,
        /// Directory (inside the user's output roots) where the certificate is written.
        #[serde(default)]
        cert_dir: Option<String>,
    },
    Format {
        device_id: String,
        #[serde(default)]
        template: Option<String>,
        /// `gpt` or `mbr` (when no template)
        #[serde(default)]
        table: Option<String>,
        /// `fs:size_mib|rest:label[:boot][:cluster=N]`
        #[serde(default)]
        parts: Vec<String>,
        #[serde(default)]
        full: bool,
        #[serde(default)]
        release: bool,
        /// Mount the new volumes when done (Linux: under /run/media/<user>; Windows: assign drive letters).
        /// `false` keeps them unmounted.
        #[serde(default)]
        mount: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// Must be the first request on a connection.
    Hello {
        token: String,
        client: String,
        version: u32,
    },
    Ping,
    ListDevices,
    /// Asks the helper process to exit (used by the GUI to restart it in another mode, and when the user quits).
    /// Refused while jobs run, unless `force`: then the running jobs are cancelled first and the helper exits once they stop.
    Shutdown {
        #[serde(default)]
        force: bool,
    },
    /// Step 1 of any destructive operation. Nothing is touched; returns the summary the user must confirm.
    Prepare {
        action: Action,
    },
    /// Step 2: confirms a prepared action. Single use, expires, and cannot come before the countdown.
    Execute {
        confirm_id: String,
        acknowledged: bool,
        typed: String,
    },
    Cancel {
        job_id: u64,
    },
    Jobs,
    Image {
        source: Source,
        dest: String,
    },
    RecoverScan {
        source: Source,
        session: String,
        #[serde(default = "yes")]
        quick: bool,
        #[serde(default = "yes")]
        deep: bool,
        #[serde(default)]
        only_deleted: bool,
        #[serde(default)]
        types: Option<Vec<String>>,
    },
    RecoverList {
        session: String,
    },
    /// SMART / NVMe health of one drive (read-only; allowed on the system disk too).
    Health {
        device_id: String,
    },
    /// Per-model hardware report (profile, TRIM / ATA / NVMe capabilities, health). With `out_dir` it is also saved as
    /// JSON + Markdown inside an output folder.
    HwReport {
        device_id: String,
        #[serde(default)]
        out_dir: Option<String>,
    },
    /// Read-only surface inspection (zero / 0xFF / data map, entropy, SHA-256): proves what a wipe left behind.
    Inspect {
        source: Source,
        #[serde(default = "default_cells")]
        cells: u32,
        #[serde(default = "yes")]
        hash: bool,
    },
    /// First bytes of one found file (base64) so the GUI can preview images/text before extracting.
    RecoverPreview {
        source: Source,
        session: String,
        /// Id of the file inside the session (not the request id).
        file_id: u64,
        #[serde(default = "default_preview")]
        max_bytes: u32,
    },
    RecoverExtract {
        source: Source,
        session: String,
        dest: String,
        #[serde(default)]
        ids: Option<Vec<u64>>,
        #[serde(default)]
        min_quality: u8,
        #[serde(default)]
        keep_paths: bool,
        #[serde(default)]
        verify_source: bool,
    },
}
fn yes() -> bool {
    true
}
fn default_cells() -> u32 {
    1024
}
fn default_preview() -> u32 {
    256 * 1024
}
pub const MAX_PREVIEW: u32 = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub id: u64,
    pub req: Request,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProtoError {
    #[error("request too large")]
    TooLarge,
    #[error("malformed request: {0}")]
    Malformed(String),
    #[error("invalid parameter: {0}")]
    Invalid(String),
}

impl ProtoError {
    pub fn code(&self) -> &'static str {
        match self {
            ProtoError::TooLarge => "too_large",
            ProtoError::Malformed(_) => "bad_request",
            ProtoError::Invalid(_) => "invalid_parameter",
        }
    }
}

fn bad<T>(m: impl Into<String>) -> Result<T, ProtoError> {
    Err(ProtoError::Invalid(m.into()))
}

fn no_ctl(s: &str, what: &str, max: usize) -> Result<(), ProtoError> {
    if s.len() > max {
        return bad(format!("{what} too long"));
    }
    if s.chars().any(|c| c.is_control()) {
        return bad(format!("{what} contains control characters"));
    }
    Ok(())
}

/// `DISK-12`, `LOOP-0` — the only shapes the helper hands out for block devices.
pub fn valid_device_id(s: &str) -> bool {
    let Some((p, n)) = s.split_once('-') else {
        return false;
    };
    matches!(p, "DISK" | "LOOP")
        && (1..=6).contains(&n.len())
        && n.bytes().all(|b| b.is_ascii_digit())
}

/// Absolute path, no control characters, no `..`, no NUL, bounded length.
pub fn validate_path(p: &str, what: &str) -> Result<(), ProtoError> {
    no_ctl(p, what, MAX_PATH)?;
    if p.is_empty() {
        return bad(format!("{what} is empty"));
    }
    let abs = p.starts_with('/')
        || (p.len() > 2
            && p.as_bytes()[1] == b':'
            && p.as_bytes()[0].is_ascii_alphabetic()
            && matches!(p.as_bytes()[2], b'\\' | b'/'));
    if !abs {
        return bad(format!("{what} must be absolute"));
    }
    if p.split(['/', '\\']).any(|c| c == "..") {
        return bad(format!("{what} must not contain '..'"));
    }
    if p.starts_with("\\\\") && !p.starts_with("\\\\?\\") {
        return bad(format!("{what}: network/device paths are not accepted"));
    }
    Ok(())
}

pub fn parse_verify(s: &str) -> Result<VerifyMode, ProtoError> {
    match s {
        "none" => Ok(VerifyMode::None),
        "last" => Ok(VerifyMode::LastPass),
        "every" => Ok(VerifyMode::EveryPass),
        o => match o
            .strip_prefix("sample:")
            .and_then(|n| n.parse::<u32>().ok())
        {
            Some(n) if (1..=100_000).contains(&n) => Ok(VerifyMode::Sample(n)),
            _ => bad("verify must be none|last|every|sample:N (1..100000)"),
        },
    }
}

pub fn parse_method(s: &str) -> Result<Method, ProtoError> {
    no_ctl(s, "method", 64)?;
    Method::parse(s).map_err(ProtoError::Invalid)
}

fn validate_source(s: &Source) -> Result<(), ProtoError> {
    match s {
        Source::Device { device_id } if valid_device_id(device_id) => Ok(()),
        Source::Device { .. } => bad("device_id"),
        Source::Image { path } => validate_path(path, "image path"),
    }
}

impl Action {
    pub fn device_id(&self) -> &str {
        match self {
            Action::Wipe { device_id, .. } | Action::Format { device_id, .. } => device_id,
        }
    }
}

impl Request {
    /// Structural validation of every field. Pure: no filesystem, no OS.
    pub fn validate(&self) -> Result<(), ProtoError> {
        match self {
            Request::Hello {
                token,
                client,
                version,
            } => {
                no_ctl(token, "token", 256)?;
                no_ctl(client, "client", 64)?;
                if *version != PROTOCOL_VERSION {
                    return bad(format!(
                        "unsupported protocol version {version} (want {PROTOCOL_VERSION})"
                    ));
                }
            }
            Request::Ping | Request::ListDevices | Request::Jobs | Request::Shutdown { .. } => {}
            Request::Prepare { action } => match action {
                Action::Wipe {
                    device_id,
                    method,
                    verify,
                    block_size,
                    cert_dir,
                    ..
                } => {
                    if !valid_device_id(device_id) {
                        return bad("device_id");
                    }
                    parse_method(method)?;
                    parse_verify(verify)?;
                    if let Some(b) = block_size {
                        if !(4096..=(64 << 20)).contains(b) || !b.is_power_of_two() {
                            return bad(
                                "block_size must be a power of two between 4 KiB and 64 MiB",
                            );
                        }
                    }
                    if let Some(d) = cert_dir {
                        validate_path(d, "cert_dir")?;
                    }
                }
                Action::Format {
                    device_id,
                    template,
                    table,
                    parts,
                    ..
                } => {
                    if !valid_device_id(device_id) {
                        return bad("device_id");
                    }
                    if let Some(t) = template {
                        if !matches!(
                            t.as_str(),
                            "usb-universal" | "linux-disk" | "windows-disk" | "bootable-usb"
                        ) {
                            return bad("unknown template");
                        }
                        if table.is_some() || !parts.is_empty() {
                            return bad("template excludes table/parts");
                        }
                    } else {
                        if !matches!(table.as_deref(), Some("gpt") | Some("mbr")) {
                            return bad("table must be gpt or mbr");
                        }
                        if parts.is_empty() || parts.len() > 16 {
                            return bad("1 to 16 partitions");
                        }
                        for p in parts {
                            no_ctl(p, "partition spec", 128)?;
                            if !p.chars().all(|c| {
                                c.is_ascii_alphanumeric()
                                    || matches!(c, ':' | '_' | '.' | '=' | '-' | ' ')
                            }) {
                                return bad("partition spec has forbidden characters");
                            }
                            crate::format::parse_part(p)
                                .map_err(|e| ProtoError::Invalid(e.to_string()))?;
                        }
                    }
                }
            },
            Request::Execute {
                confirm_id, typed, ..
            } => {
                if confirm_id.len() != 32 || !confirm_id.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return bad("confirm_id");
                }
                no_ctl(typed, "typed confirmation", 64)?;
            }
            Request::Cancel { .. } => {}
            Request::Image { source, dest } => {
                validate_source(source)?;
                validate_path(dest, "dest")?;
            }
            Request::RecoverScan {
                source,
                session,
                types,
                ..
            } => {
                validate_source(source)?;
                validate_path(session, "session")?;
                if let Some(t) = types {
                    if t.len() > 64
                        || t.iter().any(|x| {
                            x.is_empty()
                                || x.len() > 8
                                || !x.bytes().all(|b| b.is_ascii_alphanumeric())
                        })
                    {
                        return bad("types");
                    }
                }
            }
            Request::RecoverList { session } => validate_path(session, "session")?,
            Request::Health { device_id } => {
                if !valid_device_id(device_id) {
                    return bad("device_id");
                }
            }
            Request::HwReport { device_id, out_dir } => {
                if !valid_device_id(device_id) {
                    return bad("device_id");
                }
                if let Some(d) = out_dir {
                    validate_path(d, "out_dir")?;
                }
            }
            Request::Inspect { source, cells, .. } => {
                validate_source(source)?;
                if !(16..=8192).contains(cells) {
                    return bad("cells must be 16..8192");
                }
            }
            Request::RecoverPreview {
                source,
                session,
                max_bytes,
                ..
            } => {
                validate_source(source)?;
                validate_path(session, "session")?;
                if !(1..=MAX_PREVIEW).contains(max_bytes) {
                    return bad("max_bytes must be 1..1048576");
                }
            }
            Request::RecoverExtract {
                source,
                session,
                dest,
                ids,
                min_quality,
                ..
            } => {
                validate_source(source)?;
                validate_path(session, "session")?;
                validate_path(dest, "dest")?;
                if ids.as_ref().is_some_and(|l| l.len() > 100_000) || *min_quality > 100 {
                    return bad("ids/min_quality");
                }
            }
        }
        Ok(())
    }

    /// Operations that may change disks or write files as the privileged user.
    pub fn name(&self) -> &'static str {
        match self {
            Request::Hello { .. } => "hello",
            Request::Ping => "ping",
            Request::Shutdown { .. } => "shutdown",
            Request::ListDevices => "list_devices",
            Request::Prepare { .. } => "prepare",
            Request::Execute { .. } => "execute",
            Request::Cancel { .. } => "cancel",
            Request::Jobs => "jobs",
            Request::Image { .. } => "image",
            Request::RecoverScan { .. } => "recover_scan",
            Request::RecoverList { .. } => "recover_list",
            Request::Health { .. } => "health",
            Request::HwReport { .. } => "hw_report",
            Request::Inspect { .. } => "inspect",
            Request::RecoverPreview { .. } => "recover_preview",
            Request::RecoverExtract { .. } => "recover_extract",
        }
    }
}

/// Parses one request line: size limit, UTF-8, JSON object with an integer `id`, strict schema, field validation.
pub fn parse_line(line: &[u8]) -> Result<Envelope, ProtoError> {
    if line.len() > MAX_LINE {
        return Err(ProtoError::TooLarge);
    }
    let text = std::str::from_utf8(line).map_err(|_| ProtoError::Malformed("not UTF-8".into()))?;
    let mut v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| ProtoError::Malformed(e.to_string()))?;
    let obj = v
        .as_object_mut()
        .ok_or_else(|| ProtoError::Malformed("request must be a JSON object".into()))?;
    let id = obj
        .remove("id")
        .and_then(|i| i.as_u64())
        .filter(|i| *i < (1 << 53))
        .ok_or_else(|| ProtoError::Malformed("missing or invalid integer id".into()))?;
    // serde ignores unknown fields on data-less variants of internally tagged enums: check them by hand
    let extra_keys = v.as_object().is_some_and(|o| o.keys().any(|k| k != "op"));
    let req: Request =
        serde_json::from_value(v).map_err(|e| ProtoError::Malformed(e.to_string()))?;
    if extra_keys && matches!(req, Request::Ping | Request::ListDevices | Request::Jobs) {
        return Err(ProtoError::Malformed("unknown field".into()));
    }
    req.validate()?;
    Ok(Envelope { id, req })
}

/// Best-effort id of a request that failed validation (so the client can match the error to its request).
pub fn peek_id(line: &[u8]) -> Option<u64> {
    if line.len() > MAX_LINE {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(line).ok()?;
    v.get("id")?.as_u64().filter(|i| *i < (1 << 53))
}

pub fn ok_line(id: u64, result: serde_json::Value) -> String {
    serde_json::json!({ "id": id, "ok": true, "result": result }).to_string()
}
pub fn err_line(id: Option<u64>, code: &str, message: &str) -> String {
    serde_json::json!({ "id": id, "ok": false, "error": { "code": code, "message": message } })
        .to_string()
}
