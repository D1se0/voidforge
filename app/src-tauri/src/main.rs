//! Unprivileged Tauri shell. It never touches a disk: it relays validated JSON requests to the privileged helper
//! (Unix socket / loopback TCP) and forwards helper events to the web view. The helper token is injected here and
//! never reaches the web content. Requests are validated with the same parser the helper uses (defence in depth).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::sync::mpsc::{channel, Sender};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use voidforge_core::ipc::protocol::parse_line;

type Waiters = Arc<Mutex<HashMap<u64, Sender<Value>>>>;

struct Link {
    writer: Mutex<Box<dyn Write + Send>>,
    waiters: Waiters,
    next: Mutex<u64>,
    /// Cleared when the helper closes the connection (it exited).
    alive: Arc<AtomicBool>,
}
#[derive(Default)]
struct Relay(Mutex<Option<Arc<Link>>>);

/// (endpoint, token) of a helper we elevated ourselves (None when the helper is managed externally or not started yet).
static LAUNCHED: Mutex<Option<(String, String)>> = Mutex::new(None);
/// Whether the helper we start must allow destructive operations. Starts from the environment; changed only by `set_helper_mode`.
static REAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn externally_managed() -> bool {
    std::env::var("VOIDFORGE_HELPER_SOCKET").is_ok() || std::env::var("VOIDFORGE_HELPER_ADDR").is_ok()
}

fn token() -> Result<String, String> {
    if let Some((_, t)) = LAUNCHED.lock().unwrap().as_ref() {
        return Ok(t.clone());
    }
    let f = std::env::var("VOIDFORGE_HELPER_TOKEN_FILE").map_err(|_| "VOIDFORGE_HELPER_TOKEN_FILE is not set".to_string())?;
    Ok(std::fs::read_to_string(f).map_err(|e| format!("cannot read helper token: {e}"))?.trim().to_string())
}

fn rand_token() -> Result<String, String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// How the running helper was elevated ("polkit" | "sudo" | "uac"); a mode switch has to elevate again the same way.
static METHOD: Mutex<Option<String>> = Mutex::new(None);

fn user_dirs() -> Result<(String, std::path::PathBuf), String> {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).map_err(|_| "other: no home directory")?;
    let out_root = std::path::Path::new(&home).join("VoidForge");
    std::fs::create_dir_all(&out_root).map_err(|e| e.to_string())?;
    Ok((home, out_root))
}

/// Starts the privileged helper through an explicit, user-approved elevation (polkit dialog or sudo password typed in the
/// app's own dialog on Linux, UAC on Windows). Real mode is opt-in: this process was started with
/// VOIDFORGE_ALLOW_DESTRUCTIVE=1, or the user switched it on in the app (`set_helper_mode`).
/// Returns ("unix:PATH" | "tcp:127.0.0.1:PORT", token). Errors start with a stable code (`wrong_password`, `cancelled`...).
#[cfg(unix)]
fn launch_helper(method: &str, mut password: Option<String>) -> Result<(String, String), String> {
    use voidforge_helper::launch::{self, LaunchOpts, Method};
    let token = rand_token()?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("other: no exe dir")?;
    let real = REAL.load(std::sync::atomic::Ordering::SeqCst);
    let (_home, out_root) = user_dirs()?;
    let helper = ["voidforge-helper", "../lib/voidforge/voidforge-helper"].iter().map(|n| dir.join(n)).find(|p| p.exists()).ok_or("other: voidforge-helper not found next to the app")?;
    // real (not effective) uid/gid of the person running the app: the only user the helper will serve
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |k: &str| status.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).unwrap_or("").to_string();
    let (uid, gid) = (field("Uid:"), field("Gid:"));
    if uid.is_empty() || uid == "0" {
        return Err("is_root: refusing to run the GUI as root: start it as your normal user".into());
    }
    let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let m = Method::parse(method).ok_or("other: unknown elevation method")?;
    let o = LaunchOpts {
        helper: std::fs::canonicalize(&helper).unwrap_or(helper),
        socket: format!("{rt}/voidforge-helper-{uid}.sock"),
        uid,
        gid,
        out_root,
        audit_log: "/var/log/voidforge/audit.jsonl".into(),
        checkpoint_dir: "/var/lib/voidforge/checkpoints".into(),
        real,
        token_dir: std::path::PathBuf::from(&rt),
        pkexec_prog: "pkexec".into(),
        sudo_prog: "sudo".into(),
        // the user may still be typing the password / reading the polkit dialog
        timeout: Duration::from_secs(120),
    };
    let r = launch::launch(m, password.as_mut(), &o, &token);
    if let Some(p) = password.as_mut() {
        launch::scrub(p);
    }
    let (addr, mut child) = r.map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    *METHOD.lock().unwrap() = Some(m.name().to_string());
    Ok((addr, token))
}

#[cfg(windows)]
fn launch_helper(_method: &str, _password: Option<String>) -> Result<(String, String), String> {
    let token = rand_token()?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("other: no exe dir")?;
    let real = REAL.load(std::sync::atomic::Ordering::SeqCst);
    let (_home, out_root) = user_dirs()?;
    let helper = dir.join("voidforge-helper.exe");
    if !helper.exists() {
        return Err("other: voidforge-helper.exe not found next to the app".into());
    }
    let base = std::path::Path::new(&std::env::var("LOCALAPPDATA").map_err(|_| "other: no LOCALAPPDATA")?).join("VoidForge");
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let (tf, af) = (base.join("helper.token"), base.join("helper.addr"));
    let _ = std::fs::remove_file(&af);
    std::fs::write(&tf, &token).map_err(|e| e.to_string())?; // per-user profile directory: ACL limits it to this user (and admins)
    let pd = std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".into());
    let vf = std::path::Path::new(&pd).join("VoidForge");
    let mut args = format!("'serve','--token-file','{}','--announce-file','{}','--audit-log','{}','--output-root','{}','--checkpoint-dir','{}'", tf.display(), af.display(), vf.join("audit.jsonl").display(), out_root.display(), vf.join("checkpoints").display());
    if real {
        args.push_str(",'--allow-destructive'");
    }
    let ps = format!("Start-Process -Verb RunAs -WindowStyle Hidden -FilePath '{}' -ArgumentList {}", helper.display(), args);
    std::process::Command::new("powershell").args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps]).spawn().map_err(|e| e.to_string())?;
    for _ in 0..600 {
        std::thread::sleep(Duration::from_millis(200));
        if let Ok(l) = std::fs::read_to_string(&af) {
            if l.starts_with("LISTENING ") {
                *METHOD.lock().unwrap() = Some("uac".into());
                return Ok((l.trim()["LISTENING ".len()..].to_string(), token));
            }
        }
    }
    Err("cancelled: the helper did not start (UAC cancelled?)".into())
}

fn connect(app: &AppHandle) -> Result<Arc<Link>, String> {
    if !externally_managed() && LAUNCHED.lock().unwrap().is_none() {
        // the user must approve the elevation first (see `elevate`): never pop a password prompt behind their back
        return Err("not_elevated".into());
    }
    let launched = LAUNCHED.lock().unwrap().clone();
    connect_to(app, launched.as_ref())
}

fn connect_to(app: &AppHandle, launched: Option<&(String, String)>) -> Result<Arc<Link>, String> {
    let launched = launched.cloned();
    let (sock_env, addr_env) = match launched {
        Some((e, _)) if e.starts_with("unix:") => (Some(e[5..].to_string()), None),
        Some((e, _)) => (None, Some(e[4..].to_string())),
        None => (std::env::var("VOIDFORGE_HELPER_SOCKET").ok(), std::env::var("VOIDFORGE_HELPER_ADDR").ok()),
    };
    let (reader, writer): (Box<dyn std::io::Read + Send>, Box<dyn Write + Send>) = if let Some(sock) = sock_env {
        #[cfg(unix)]
        {
            let s = std::os::unix::net::UnixStream::connect(&sock).map_err(|e| format!("cannot connect to helper socket: {e}"))?;
            (Box::new(s.try_clone().map_err(|e| e.to_string())?), Box::new(s))
        }
        #[cfg(not(unix))]
        {
            let _ = sock;
            return Err("unix sockets unavailable".into());
        }
    } else if let Some(addr) = addr_env {
        if !addr.starts_with("127.0.0.1:") {
            return Err("helper address must be on 127.0.0.1".into());
        }
        let s = std::net::TcpStream::connect(&addr).map_err(|e| format!("cannot connect to helper: {e}"))?;
        (Box::new(s.try_clone().map_err(|e| e.to_string())?), Box::new(s))
    } else {
        return Err("no helper configured (VOIDFORGE_HELPER_SOCKET or VOIDFORGE_HELPER_ADDR)".into());
    };
    let waiters: Waiters = Arc::new(Mutex::new(HashMap::new()));
    let w2 = waiters.clone();
    let app = app.clone();
    let alive = Arc::new(AtomicBool::new(true));
    let alive2 = alive.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if v.get("event").is_some() {
                let _ = app.emit("helper-event", v);
            } else if let Some(id) = v.get("id").and_then(Value::as_u64) {
                if let Some(tx) = w2.lock().unwrap().remove(&id) {
                    let _ = tx.send(v);
                }
            }
        }
        alive2.store(false, Ordering::SeqCst);
    });
    Ok(Arc::new(Link { writer: Mutex::new(writer), waiters, next: Mutex::new(1), alive }))
}

fn send(link: &Link, req: Value) -> Result<Value, String> {
    send_within(link, req, Duration::from_secs(120))
}

fn send_within(link: &Link, mut req: Value, wait: Duration) -> Result<Value, String> {
    let id = {
        let mut n = link.next.lock().unwrap();
        *n += 1;
        *n
    };
    req["id"] = json!(id);
    let line = req.to_string();
    parse_line(line.as_bytes()).map_err(|e| format!("request rejected locally: {e}"))?;
    let (tx, rx) = channel();
    link.waiters.lock().unwrap().insert(id, tx);
    {
        let mut w = link.writer.lock().unwrap();
        writeln!(w, "{line}").and_then(|_| w.flush()).map_err(|e| format!("helper connection lost: {e}"))?;
    }
    rx.recv_timeout(wait).map_err(|_| "helper did not answer".to_string())
}

#[tauri::command]
fn helper_call(app: AppHandle, relay: State<Relay>, request: Value) -> Result<Value, String> {
    let mut request = request;
    if request.get("op").and_then(Value::as_str) == Some("hello") {
        // (re)connect on hello; the web content never sees the token
        let link = connect(&app)?;
        request["token"] = json!(token()?);
        request["version"] = json!(voidforge_core::ipc::protocol::PROTOCOL_VERSION);
        *relay.0.lock().unwrap() = Some(link);
    }
    let link = relay.0.lock().unwrap().clone().ok_or("not connected: send hello first")?;
    send(&link, request)
}

/// Where recovered files and scan sessions go by default, and the OS the GUI runs on.
#[tauri::command]
fn app_info() -> Value {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default();
    let sep = if cfg!(windows) { "\\" } else { "/" };
    json!({ "out_root": format!("{home}{sep}VoidForge"), "platform": std::env::consts::OS })
}

/// Stops the privileged helper this app started (never one managed externally): running jobs are cancelled, the helper
/// is told to exit, and we wait until it has closed the connection. Idempotent; safe to call when nothing is running.
fn stop_helper(app: &AppHandle) {
    if externally_managed() {
        return;
    }
    let relay = app.state::<Relay>();
    let mut link = relay.0.lock().unwrap().take();
    let launched = LAUNCHED.lock().unwrap().take();
    if link.is_none() && launched.is_some() {
        // elevated but never connected (e.g. the user quit right after approving): connect once, just to stop it
        if let (Ok(l), Ok(tok)) = (connect_to(app, launched.as_ref()), launched.as_ref().map(|(_, t)| t.clone()).ok_or(())) {
            let hello = send_within(&l, json!({ "op": "hello", "token": tok, "client": "voidforge-gui", "version": voidforge_core::ipc::protocol::PROTOCOL_VERSION }), Duration::from_secs(10));
            if hello.map(|r| r["ok"] == json!(true)).unwrap_or(false) {
                link = Some(l);
            }
        }
    }
    if let Some(l) = link {
        // `force`: the user is quitting, so whatever is still running is cancelled first (the helper audits it)
        let _ = send_within(&l, json!({ "op": "shutdown", "force": true }), Duration::from_secs(40));
        let t = Instant::now();
        while l.alive.load(Ordering::SeqCst) && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    if let Some((e, _)) = launched {
        if let Some(sock) = e.strip_prefix("unix:") {
            let _ = std::fs::remove_file(sock);
        }
    }
}

static QUITTING: AtomicBool = AtomicBool::new(false);

fn quit_app(app: &AppHandle) {
    if QUITTING.swap(true, Ordering::SeqCst) {
        return;
    }
    stop_helper(app);
    app.exit(0);
}

/// The QUIT button: closes the helper and then the whole application.
#[tauri::command(async)]
fn quit(app: AppHandle) {
    quit_app(&app);
}

/// What the start-up dialog needs: is a helper already running, and which elevation methods this machine offers.
#[tauri::command]
fn elevation_status() -> Value {
    #[cfg(unix)]
    let (methods, is_root) = (voidforge_helper::launch::available_methods(), std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().any(|l| l.starts_with("Uid:") && l.split_whitespace().nth(1) == Some("0")));
    #[cfg(windows)]
    let (methods, is_root) = (vec!["uac"], false);
    let ready = externally_managed() || LAUNCHED.lock().unwrap().is_some();
    json!({
        "ready": ready,
        "externally_managed": externally_managed(),
        "platform": std::env::consts::OS,
        "methods": methods,
        "method": METHOD.lock().unwrap().clone(),
        "real": REAL.load(std::sync::atomic::Ordering::SeqCst),
        "is_root": is_root,
    })
}

/// Runs on the user's explicit click in the start-up dialog. `password` is only used by the sudo method, goes straight to
/// `sudo -S` and is zeroed afterwards.
#[tauri::command]
fn elevate(relay: State<Relay>, method: String, password: Option<String>) -> Result<Value, String> {
    if externally_managed() {
        return Ok(json!({ "ready": true }));
    }
    if LAUNCHED.lock().unwrap().is_some() {
        return Ok(json!({ "ready": true }));
    }
    *relay.0.lock().unwrap() = None;
    let l = launch_helper(&method, password)?;
    *LAUNCHED.lock().unwrap() = Some(l);
    Ok(json!({ "ready": true }))
}

/// Restarts the privileged helper in real or dry-run mode. Real mode needs a fresh elevation (password prompt / UAC): the
/// user's explicit act of switching it on is what authorises destructive operations; the web content cannot do it silently
/// because the elevation dialog is drawn by the operating system (or is our own password dialog, for sudo).
#[tauri::command]
fn set_helper_mode(relay: State<Relay>, real: bool, password: Option<String>) -> Result<Value, String> {
    if externally_managed() {
        return Err("other: the helper is managed externally; restart it yourself in the mode you want".into());
    }
    let method = METHOD.lock().unwrap().clone().unwrap_or_else(|| if cfg!(windows) { "uac".into() } else { "polkit".into() });
    if method == "sudo" && password.as_deref().unwrap_or("").is_empty() {
        return Err("need_password".into());
    }
    let old = relay.0.lock().unwrap().clone();
    if let Some(link) = old {
        let r = send(&link, json!({ "op": "shutdown" }))?;
        if r["ok"] != json!(true) {
            return Err(r["error"]["message"].as_str().unwrap_or("the helper refused to stop").to_string());
        }
        std::thread::sleep(Duration::from_millis(800));
    }
    *relay.0.lock().unwrap() = None;
    *LAUNCHED.lock().unwrap() = None;
    REAL.store(real, std::sync::atomic::Ordering::SeqCst);
    // could not elevate (cancelled / wrong password): the old helper is gone; the GUI shows the start-up dialog again
    let l = launch_helper(&method, password)?;
    *LAUNCHED.lock().unwrap() = Some(l);
    Ok(json!({ "restarted": true, "real": real }))
}

fn main() {
    REAL.store(std::env::var("VOIDFORGE_ALLOW_DESTRUCTIVE").as_deref() == Ok("1"), std::sync::atomic::Ordering::SeqCst);
    tauri::Builder::default()
        .manage(Relay::default())
        // the window's own close button ends the app the same way QUIT does: the privileged helper never outlives it
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let app = window.app_handle().clone();
                std::thread::spawn(move || quit_app(&app));
            }
        })
        .invoke_handler(tauri::generate_handler![helper_call, set_helper_mode, app_info, elevation_status, elevate, quit])
        .run(tauri::generate_context!())
        .expect("error while running VoidForge");
}
