use crate::{jobs, paths};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use voidforge_core::audit::{AuditLog, NewEntry};
use voidforge_core::device::{DeviceInfo, DeviceProvider};
use voidforge_core::format::{parse_part, template, FormatPlan, TableKind, TargetOs};
use voidforge_core::ipc::protocol::{self as proto, Action, Envelope, ProtoError, Request, Source};
use voidforge_core::platform::CommandRunner;
use voidforge_core::safety::{
    Caller, Confirmation, Guard, Mode, Operation, SafetyConfig, SafetyError,
};
use voidforge_core::wipe::engine::WipeControl;

/// (path, size hint, mount points of the source, device id)
pub(crate) type SourceInfo = (PathBuf, Option<u64>, Vec<String>, Option<String>);
pub type Out = Arc<Mutex<Box<dyn Write + Send>>>;
pub type ProviderFactory = Arc<dyn Fn() -> Box<dyn DeviceProvider> + Send + Sync>;

pub struct Services {
    pub provider: ProviderFactory,
    pub runner: Arc<dyn CommandRunner + Send + Sync>,
    pub os: TargetOs,
}

pub struct HelperConfig {
    /// `override_system` and `cli_assume_yes` are forced off by [`Shared::new`].
    pub safety: SafetyConfig,
    pub audit_path: PathBuf,
    pub token: String,
    /// Unprivileged user this helper serves (files it creates are handed to them).
    pub user_uid: Option<u32>,
    pub user_gid: Option<u32>,
    pub output_roots: Vec<PathBuf>,
    pub checkpoint_dir: PathBuf,
    /// Minimum time between `prepare` and `execute` (the GUI's cancellable countdown, enforced server-side).
    pub min_confirm_delay: Duration,
    pub confirm_ttl: Duration,
    pub max_jobs: usize,
    pub rate_per_sec: u32,
    pub cert_key: Option<Vec<u8>>,
    pub direct_io: bool,
    /// Only the real helper binary sets this: lets an authenticated client stop the process (never in tests).
    pub allow_shutdown: bool,
}

impl HelperConfig {
    pub fn new(
        safety: SafetyConfig,
        audit_path: PathBuf,
        token: String,
        checkpoint_dir: PathBuf,
    ) -> Self {
        HelperConfig {
            safety,
            audit_path,
            token,
            user_uid: None,
            user_gid: None,
            output_roots: vec![],
            checkpoint_dir,
            min_confirm_delay: Duration::from_secs(5),
            confirm_ttl: Duration::from_secs(120),
            max_jobs: 2,
            rate_per_sec: 100,
            cert_key: std::env::var("VOIDFORGE_CERT_KEY")
                .ok()
                .map(String::into_bytes),
            direct_io: true,
            allow_shutdown: false,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Fingerprint {
    path: String,
    size: u64,
    serial: Option<String>,
    model: String,
}
impl Fingerprint {
    fn of(d: &DeviceInfo) -> Self {
        Fingerprint {
            path: d.path.clone(),
            size: d.size_bytes,
            serial: d.serial.clone(),
            model: d.model.clone(),
        }
    }
}

struct Pending {
    action: Action,
    fp: Fingerprint,
    created: Instant,
}

pub(crate) struct JobRec {
    pub id: u64,
    pub kind: String,
    pub device_id: Option<String>,
    pub status: String,
    pub started_unix: u64,
    pub result: Option<serde_json::Value>,
    pub ctrl: WipeControl,
    pub cancel: Arc<AtomicBool>,
}

pub struct Shared {
    pub(crate) cfg: HelperConfig,
    pub(crate) svc: Services,
    audit: Mutex<AuditLog>,
    pending: Mutex<HashMap<String, Pending>>,
    pub(crate) jobs: Mutex<HashMap<u64, JobRec>>,
    next_job: AtomicU64,
    busy: Mutex<HashSet<String>>,
}

pub(crate) struct Fail {
    pub code: &'static str,
    pub msg: String,
}
pub(crate) fn fail<T>(code: &'static str, msg: impl Into<String>) -> Result<T, Fail> {
    Err(Fail {
        code,
        msg: msg.into(),
    })
}
impl From<ProtoError> for Fail {
    fn from(e: ProtoError) -> Self {
        Fail {
            code: e.code(),
            msg: e.to_string(),
        }
    }
}
fn forbidden(e: SafetyError) -> Fail {
    Fail {
        code: "forbidden",
        msg: e.to_string(),
    }
}

pub(crate) fn send(out: &Out, line: &str) {
    if let Ok(mut w) = out.lock() {
        let _ = w.write_all(line.as_bytes());
        let _ = w.write_all(b"\n");
        let _ = w.flush();
    }
}

pub enum Line {
    Eof,
    Data(Vec<u8>),
    TooLong,
}

/// Reads one line without ever buffering more than `max` bytes.
pub fn read_limited<R: BufRead>(r: &mut R, max: usize) -> std::io::Result<Line> {
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let chunk = r.fill_buf()?;
        if chunk.is_empty() {
            return Ok(if buf.is_empty() {
                Line::Eof
            } else {
                Line::Data(buf)
            });
        }
        match chunk.iter().position(|&b| b == b'\n') {
            Some(i) => {
                if buf.len() + i > max {
                    r.consume(i + 1);
                    return Ok(Line::TooLong);
                }
                buf.extend_from_slice(&chunk[..i]);
                r.consume(i + 1);
                if buf.last() == Some(&b'\r') {
                    buf.pop();
                }
                return Ok(Line::Data(buf));
            }
            None => {
                let n = chunk.len();
                if buf.len() + n > max {
                    r.consume(n);
                    return Ok(Line::TooLong);
                }
                buf.extend_from_slice(chunk);
                r.consume(n);
            }
        }
    }
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let mut d = (a.len() != b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        d |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    d == 0
}

pub fn random_hex(n: usize) -> String {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).expect("OS randomness");
    hex::encode(b)
}

struct Conn {
    authed: bool,
    auth_fails: u32,
    window: Instant,
    count: u32,
    strikes: u32,
}

impl Shared {
    pub fn new(mut cfg: HelperConfig, svc: Services) -> Result<Arc<Shared>, String> {
        // Whatever the environment says: the helper never overrides protections and never skips confirmations.
        cfg.safety.override_system = false;
        cfg.safety.cli_assume_yes = false;
        if cfg.token.len() < 32 {
            return Err("authentication token must be at least 32 characters".into());
        }
        let audit = AuditLog::open(&cfg.audit_path).map_err(|e| {
            format!("cannot open audit log (the helper does not run without it): {e}")
        })?;
        std::fs::create_dir_all(&cfg.checkpoint_dir).map_err(|e| e.to_string())?;
        Ok(Arc::new(Shared {
            cfg,
            svc,
            audit: Mutex::new(audit),
            pending: Mutex::new(HashMap::new()),
            jobs: Mutex::new(HashMap::new()),
            next_job: AtomicU64::new(1),
            busy: Mutex::new(HashSet::new()),
        }))
    }

    pub(crate) fn audit(
        &self,
        dev: Option<&DeviceInfo>,
        op: &str,
        method: &str,
        mode: &str,
        result: &str,
        details: serde_json::Value,
    ) {
        if let Ok(mut l) = self.audit.lock() {
            let _ = l.append(NewEntry {
                device_id: dev.map(|d| d.id.as_str()).unwrap_or("-"),
                device_path: dev.map(|d| d.path.as_str()).unwrap_or("-"),
                operation: op,
                method,
                mode,
                result,
                details,
            });
        }
    }

    pub(crate) fn guard(&self) -> Guard {
        Guard::new(self.cfg.safety.clone())
    }

    pub(crate) fn device(&self, id: &str) -> Result<DeviceInfo, Fail> {
        let list = (self.svc.provider)().list().map_err(|e| Fail {
            code: "internal",
            msg: e.to_string(),
        })?;
        // exact id match only: never resolve by path or by case-insensitive guess
        list.into_iter().find(|d| d.id == id).ok_or(Fail {
            code: "not_found",
            msg: format!("no such device: {id}"),
        })
    }

    pub(crate) fn out_path(&self, raw: &str) -> Result<PathBuf, Fail> {
        paths::resolve_output(raw, &self.cfg.output_roots).map_err(|m| Fail {
            code: "forbidden",
            msg: m,
        })
    }

    /// Runs one connection until EOF / protocol abuse. `reader`/`writer` are the two halves of the transport.
    pub fn serve<R: BufRead, W: Write + Send + 'static>(
        self: &Arc<Self>,
        mut reader: R,
        writer: W,
    ) {
        let out: Out = Arc::new(Mutex::new(Box::new(writer)));
        let mut st = Conn {
            authed: false,
            auth_fails: 0,
            window: Instant::now(),
            count: 0,
            strikes: 0,
        };
        loop {
            let line = match read_limited(&mut reader, proto::MAX_LINE) {
                Ok(Line::Data(l)) => l,
                Ok(Line::Eof) | Err(_) => break,
                Ok(Line::TooLong) => {
                    send(
                        &out,
                        &proto::err_line(
                            None,
                            "too_large",
                            "request exceeds the size limit; closing connection",
                        ),
                    );
                    self.audit(
                        None,
                        "ipc",
                        "-",
                        "-",
                        "rejected",
                        serde_json::json!({ "reason": "line too long" }),
                    );
                    break;
                }
            };
            if line.iter().all(|b| b.is_ascii_whitespace()) {
                continue;
            }
            if st.window.elapsed() >= Duration::from_secs(1) {
                st.window = Instant::now();
                st.count = 0;
            }
            st.count += 1;
            if st.count > self.cfg.rate_per_sec {
                st.strikes += 1;
                send(
                    &out,
                    &proto::err_line(None, "rate_limited", "too many requests"),
                );
                if st.strikes > 20 {
                    self.audit(
                        None,
                        "ipc",
                        "-",
                        "-",
                        "rejected",
                        serde_json::json!({ "reason": "rate abuse, connection closed" }),
                    );
                    break;
                }
                continue;
            }
            let env = match proto::parse_line(&line) {
                Ok(e) => e,
                Err(e) => {
                    st.strikes += 1;
                    send(
                        &out,
                        &proto::err_line(proto::peek_id(&line), e.code(), &e.to_string()),
                    );
                    if st.strikes <= 5 {
                        self.audit(
                            None,
                            "ipc",
                            "-",
                            "-",
                            "rejected",
                            serde_json::json!({ "reason": e.to_string() }),
                        );
                    }
                    if st.strikes > 50 {
                        break;
                    }
                    continue;
                }
            };
            let name = env.req.name();
            if !st.authed && !matches!(env.req, Request::Hello { .. }) {
                send(
                    &out,
                    &proto::err_line(Some(env.id), "unauthenticated", "send hello first"),
                );
                self.audit(
                    None,
                    "ipc",
                    name,
                    "-",
                    "rejected",
                    serde_json::json!({ "reason": "unauthenticated" }),
                );
                st.strikes += 1;
                if st.strikes > 5 {
                    break;
                }
                continue;
            }
            match self.dispatch(&mut st, &out, env.clone()) {
                Ok(v) => send(&out, &proto::ok_line(env.id, v)),
                Err(f) => {
                    send(&out, &proto::err_line(Some(env.id), f.code, &f.msg));
                    self.audit(
                        None,
                        "ipc",
                        name,
                        "-",
                        "rejected",
                        serde_json::json!({ "code": f.code, "reason": f.msg }),
                    );
                    if f.code == "auth_failed" && st.auth_fails >= 3 {
                        break;
                    }
                }
            }
        }
    }

    fn dispatch(
        self: &Arc<Self>,
        st: &mut Conn,
        out: &Out,
        env: Envelope,
    ) -> Result<serde_json::Value, Fail> {
        use serde_json::json;
        match env.req {
            Request::Hello { token, client, .. } => {
                if !ct_eq(token.as_bytes(), self.cfg.token.as_bytes()) {
                    st.auth_fails += 1;
                    std::thread::sleep(Duration::from_millis(300));
                    return fail("auth_failed", "bad token");
                }
                st.authed = true;
                self.audit(None, "ipc", "hello", "-", "ok", json!({ "client": client }));
                Ok(json!({
                    "protocol": proto::PROTOCOL_VERSION,
                    "version": voidforge_core::VERSION,
                    "mode": if self.cfg.safety.allow_destructive { "real" } else { "dry-run" },
                    "test_mode": self.cfg.safety.test_devices.is_some(),
                    "min_confirm_delay_secs": self.cfg.min_confirm_delay.as_secs(),
                }))
            }
            Request::Ping => Ok(json!({ "pong": true })),
            Request::Shutdown { force } => {
                if !self.cfg.allow_shutdown {
                    return fail("forbidden", "shutdown is not enabled on this helper");
                }
                let running = |s: &Self| {
                    s.jobs
                        .lock()
                        .unwrap()
                        .values()
                        .filter(|j| j.status == "running")
                        .map(|j| j.id)
                        .collect::<Vec<_>>()
                };
                let mut cancelled = running(self);
                if !cancelled.is_empty() {
                    if !force {
                        return fail("busy", "jobs are still running");
                    }
                    // the user quit the application: stop what is running, give it time to wind down cleanly
                    for j in self.jobs.lock().unwrap().values() {
                        if j.status == "running" {
                            j.ctrl.cancel();
                            j.cancel.store(true, Ordering::SeqCst);
                        }
                    }
                    let t = std::time::Instant::now();
                    while !running(self).is_empty() && t.elapsed() < Duration::from_secs(15) {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
                let still = running(self);
                cancelled.retain(|id| !still.contains(id));
                self.audit(
                    None,
                    "ipc",
                    "shutdown",
                    "-",
                    "ok",
                    json!({ "forced": force, "cancelled_jobs": cancelled, "still_running": still }),
                );
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_millis(300));
                    std::process::exit(0);
                });
                Ok(json!({ "stopping": true, "cancelled_jobs": cancelled }))
            }
            Request::ListDevices => {
                let devs = (self.svc.provider)().list().map_err(|e| Fail {
                    code: "internal",
                    msg: e.to_string(),
                })?;
                let v: Vec<_> = devs
                    .iter()
                    .map(|d| {
                        let mut v = serde_json::to_value(d).unwrap_or_default();
                        v["protected"] = json!(d.is_protected());
                        v["protection_reasons"] = json!(d.protection_reasons());
                        v["releasable"] = json!(d.releasable());
                        v["profile"] = json!(voidforge_core::profile::profile(d));
                        v
                    })
                    .collect();
                Ok(json!({ "devices": v }))
            }
            Request::Prepare { action } => self.prepare(&action),
            Request::Execute {
                confirm_id,
                acknowledged,
                typed,
            } => self.execute(out, &confirm_id, acknowledged, &typed),
            Request::Cancel { job_id } => {
                let jobs = self.jobs.lock().unwrap();
                let Some(j) = jobs.get(&job_id) else {
                    return fail("not_found", "no such job");
                };
                j.ctrl.cancel();
                j.cancel.store(true, Ordering::SeqCst);
                self.audit(None, "ipc", "cancel", "-", "ok", json!({ "job": job_id }));
                Ok(json!({ "cancelling": true }))
            }
            Request::Jobs => {
                let jobs = self.jobs.lock().unwrap();
                let mut v: Vec<_> = jobs.values().map(|j| json!({ "id": j.id, "kind": j.kind, "device_id": j.device_id, "status": j.status, "started_unix": j.started_unix, "result": j.result })).collect();
                v.sort_by_key(|x| x["id"].as_u64());
                Ok(json!({ "jobs": v }))
            }
            Request::Image { source, dest } => {
                jobs::start_readonly(self, out, jobs::ReadOnlyJob::Image { source, dest })
            }
            Request::RecoverScan {
                source,
                session,
                quick,
                deep,
                only_deleted,
                types,
            } => jobs::start_readonly(
                self,
                out,
                jobs::ReadOnlyJob::Scan {
                    source,
                    session,
                    quick,
                    deep,
                    only_deleted,
                    types,
                },
            ),
            Request::Health { device_id } => {
                // read-only: allowed for any disk, the system disk included
                let d = self.device(&device_id)?;
                let h = voidforge_core::health::collect(&d);
                self.audit(
                    Some(&d),
                    "health",
                    "-",
                    "read-only",
                    "ok",
                    json!({ "overall": h.overall }),
                );
                Ok(json!({ "health": h }))
            }
            Request::HwReport { device_id, out_dir } => {
                let d = self.device(&device_id)?;
                let profile = voidforge_core::profile::profile(&d);
                let caps = voidforge_core::wipe::hw::capabilities(&d);
                let health = voidforge_core::health::collect(&d);
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|t| t.as_secs())
                    .unwrap_or(0);
                let report = voidforge_core::hwreport::build(&d, &profile, &caps, &health, now);
                let markdown = voidforge_core::hwreport::markdown(&report);
                let mut saved = json!(null);
                if let Some(dir) = out_dir {
                    let dir = self.out_path(&dir)?;
                    let stem = voidforge_core::hwreport::stem(&d);
                    let io = |e: std::io::Error| Fail {
                        code: "io",
                        msg: e.to_string(),
                    };
                    std::fs::create_dir_all(&dir).map_err(io)?;
                    let (j, m) = (
                        dir.join(format!("{stem}.json")),
                        dir.join(format!("{stem}.md")),
                    );
                    std::fs::write(&j, serde_json::to_vec_pretty(&report).unwrap_or_default())
                        .map_err(io)?;
                    std::fs::write(&m, &markdown).map_err(io)?;
                    paths::give_to_user(&dir, self.cfg.user_uid, self.cfg.user_gid);
                    saved = json!({ "json": j, "markdown": m });
                }
                self.audit(
                    Some(&d),
                    "hw_report",
                    "-",
                    "read-only",
                    "ok",
                    json!({ "saved": saved }),
                );
                Ok(json!({ "report": report, "markdown": markdown, "saved": saved }))
            }
            Request::RecoverList { session } => jobs::recover_list(self, &session),
            Request::Inspect {
                source,
                cells,
                hash,
            } => jobs::start_readonly(
                self,
                out,
                jobs::ReadOnlyJob::Inspect {
                    source,
                    cells,
                    hash,
                },
            ),
            Request::RecoverPreview {
                source,
                session,
                file_id,
                max_bytes,
            } => jobs::recover_preview(self, &source, &session, file_id, max_bytes),
            Request::RecoverExtract {
                source,
                session,
                dest,
                ids,
                min_quality,
                keep_paths,
                verify_source,
            } => jobs::start_readonly(
                self,
                out,
                jobs::ReadOnlyJob::Extract {
                    source,
                    session,
                    dest,
                    ids,
                    min_quality,
                    keep_paths,
                    verify_source,
                },
            ),
        }
    }

    pub(crate) fn build_plan(&self, action: &Action) -> Result<FormatPlan, Fail> {
        let Action::Format {
            template: t,
            table,
            parts,
            full,
            ..
        } = action
        else {
            return fail("internal", "not a format action");
        };
        let mut plan = if let Some(t) = t {
            template(t).ok_or(Fail {
                code: "invalid_parameter",
                msg: "unknown template".into(),
            })?
        } else {
            let kind = if table.as_deref() == Some("mbr") {
                TableKind::Mbr
            } else {
                TableKind::Gpt
            };
            let ps: Result<Vec<_>, _> = parts.iter().map(|p| parse_part(p)).collect();
            FormatPlan::new(
                kind,
                ps.map_err(|e| Fail {
                    code: "invalid_parameter",
                    msg: e.to_string(),
                })?,
            )
        };
        plan.quick = !*full;
        Ok(plan)
    }

    fn prepare(&self, action: &Action) -> Result<serde_json::Value, Fail> {
        use serde_json::json;
        let dev = self.device(action.device_id())?;
        let (op, release, mut summary) = match action {
            Action::Wipe {
                method,
                verify,
                release,
                cert_dir,
                ..
            } => {
                if let Some(d) = cert_dir {
                    self.out_path(d)?;
                }
                let m = proto::parse_method(method)?;
                (
                    Operation::Wipe,
                    *release,
                    vec![
                        format!(
                            "ERASE ALL DATA on {} ({}, {} GiB) with method {}",
                            dev.id,
                            dev.model,
                            dev.size_bytes >> 30,
                            m.info().id
                        ),
                        format!("verification: {verify}"),
                    ],
                )
            }
            Action::Format { release, mount, .. } => {
                let plan = self.build_plan(action)?;
                let r = plan
                    .resolve(dev.size_bytes, self.svc.os)
                    .map_err(|e| Fail {
                        code: "invalid_parameter",
                        msg: e.to_string(),
                    })?;
                let mut s = vec![format!(
                    "ERASE ALL DATA on {} ({}, {} GiB) and create {} partition(s):",
                    dev.id,
                    dev.model,
                    dev.size_bytes >> 30,
                    r.len()
                )];
                for (i, p) in r.iter().enumerate() {
                    s.push(format!(
                        "  {}. {:?} {} MiB{}",
                        i + 1,
                        p.spec.fs,
                        p.size_bytes >> 20,
                        p.spec
                            .label
                            .as_ref()
                            .map(|l| format!(" \"{l}\""))
                            .unwrap_or_default()
                    ));
                }
                s.push(
                    if *mount {
                        "when done: mount the new volume(s) for you"
                    } else {
                        "when done: leave the new volume(s) unmounted"
                    }
                    .to_string(),
                );
                (Operation::Format, *release, s)
            }
        };
        let g = self.guard();
        let probe = Confirmation {
            acknowledged: true,
            typed_id: dev.id.clone(),
        };
        let auth = match g.authorize(&dev, op, Caller::Gui, &probe) {
            Ok(a) => a,
            Err(SafetyError::Protected { .. }) if release && dev.releasable() => g
                .authorize(&dev.without_mounts(), op, Caller::Gui, &probe)
                .map_err(forbidden)?,
            Err(e) => {
                self.audit(
                    Some(&dev),
                    "prepare",
                    "-",
                    "blocked",
                    "blocked",
                    json!({ "reason": e.to_string() }),
                );
                return Err(forbidden(e));
            }
        };
        if auth.mode == Mode::DryRun {
            summary.push("DRY-RUN: the helper is not in real mode, nothing will be written".into());
        }
        let id = random_hex(16);
        {
            let mut p = self.pending.lock().unwrap();
            p.retain(|_, v| v.created.elapsed() < self.cfg.confirm_ttl);
            if p.len() >= 16 {
                return fail("busy", "too many unconfirmed operations");
            }
            p.insert(
                id.clone(),
                Pending {
                    action: action.clone(),
                    fp: Fingerprint::of(&dev),
                    created: Instant::now(),
                },
            );
        }
        let mode = jobs::mode_str(auth.mode);
        self.audit(
            Some(&dev),
            "prepare",
            "-",
            mode,
            "ok",
            json!({ "action": action }),
        );
        Ok(json!({
            "confirm_id": id,
            "mode": mode,
            "device": { "id": dev.id, "path": dev.path, "model": dev.model, "size_bytes": dev.size_bytes },
            "summary": summary,
            "type_to_confirm": format!("type the disk id ({}) or the last 4 characters of its serial number", dev.id),
            "min_delay_secs": self.cfg.min_confirm_delay.as_secs(),
            "expires_in_secs": self.cfg.confirm_ttl.as_secs(),
        }))
    }

    fn execute(
        self: &Arc<Self>,
        out: &Out,
        confirm_id: &str,
        acknowledged: bool,
        typed: &str,
    ) -> Result<serde_json::Value, Fail> {
        use serde_json::json;
        let pend = {
            let mut p = self.pending.lock().unwrap();
            let Some(e) = p.get(confirm_id) else {
                return fail("not_found", "unknown or already used confirmation");
            };
            if e.created.elapsed() >= self.cfg.confirm_ttl {
                p.remove(confirm_id);
                return fail("expired", "confirmation expired; prepare again");
            }
            if e.created.elapsed() < self.cfg.min_confirm_delay {
                // keeps the token: the countdown is not over yet
                return fail("too_early", "the confirmation countdown has not finished");
            }
            p.remove(confirm_id).expect("present") // single use: even a wrong phrase burns it
        };
        let dev = self.device(pend.action.device_id())?;
        if Fingerprint::of(&dev) != pend.fp {
            self.audit(
                Some(&dev),
                "execute",
                "-",
                "-",
                "blocked",
                json!({ "reason": "device changed since prepare" }),
            );
            return fail("device_changed", "the device changed since it was prepared");
        }
        let op = if matches!(pend.action, Action::Wipe { .. }) {
            Operation::Wipe
        } else {
            Operation::Format
        };
        let release = matches!(
            pend.action,
            Action::Wipe { release: true, .. } | Action::Format { release: true, .. }
        );
        let conf = Confirmation {
            acknowledged,
            typed_id: typed.to_string(),
        };
        let g = self.guard();
        let mut release_needed = false;
        let auth = match g.authorize(&dev, op, Caller::Gui, &conf) {
            Ok(a) => a,
            Err(SafetyError::Protected { .. }) if release && dev.releasable() => {
                release_needed = true;
                g.authorize(&dev.without_mounts(), op, Caller::Gui, &conf)
                    .map_err(forbidden)?
            }
            Err(e) => {
                self.audit(
                    Some(&dev),
                    "execute",
                    "-",
                    "blocked",
                    "blocked",
                    json!({ "reason": e.to_string() }),
                );
                return Err(forbidden(e));
            }
        };
        let job = jobs::new_job(
            self,
            if op == Operation::Wipe {
                "wipe"
            } else {
                "format"
            },
            Some(&dev.id),
        )?;
        let (ctrl, cancel) = jobs::handles(self, job);
        let (sh, o, a2, d2) = (self.clone(), out.clone(), pend.action.clone(), dev.clone());
        let mode = jobs::mode_str(auth.mode);
        std::thread::spawn(move || {
            jobs::run_destructive(sh, o, job, a2, d2, auth, conf, release_needed, ctrl, cancel)
        });
        Ok(json!({ "job_id": job, "mode": mode }))
    }

    pub(crate) fn lock_device(&self, id: &str) -> Result<(), Fail> {
        if !self.busy.lock().unwrap().insert(id.to_string()) {
            return fail("busy", format!("{id} already has a running operation"));
        }
        Ok(())
    }
    pub(crate) fn unlock_device(&self, id: &str) {
        self.busy.lock().unwrap().remove(id);
    }
    pub(crate) fn next_job_id(&self) -> u64 {
        self.next_job.fetch_add(1, Ordering::SeqCst)
    }
    pub(crate) fn source_device(&self, s: &Source) -> Result<SourceInfo, Fail> {
        match s {
            Source::Device { device_id } => {
                let d = self.device(device_id)?;
                // read-only operations are allowed on any disk, system disk included
                self.guard()
                    .authorize(
                        &d,
                        Operation::ReadOnly,
                        Caller::Gui,
                        &Confirmation::default(),
                    )
                    .map_err(forbidden)?;
                let mounts = d
                    .partitions
                    .iter()
                    .flat_map(|p| p.mountpoints.clone())
                    .collect();
                Ok((
                    PathBuf::from(&d.path),
                    Some(d.size_bytes),
                    mounts,
                    Some(d.id),
                ))
            }
            Source::Image { path } => {
                let p = PathBuf::from(path);
                if !paths::user_can_read(&p, self.cfg.user_uid) {
                    return fail("forbidden", "image not readable by the requesting user");
                }
                Ok((p, None, vec![], None))
            }
        }
    }
}
