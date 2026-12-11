//! Unprivileged Tauri shell. It never touches a disk: it relays validated JSON requests to the privileged helper
//! (Unix socket / loopback TCP) and forwards helper events to the web view. The helper token is injected here and
//! never reaches the web content. Requests are validated with the same parser the helper uses (defence in depth).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use voidforge_core::ipc::protocol::parse_line;

type Waiters = Arc<Mutex<HashMap<u64, Sender<Value>>>>;

struct Link {
    writer: Mutex<Box<dyn Write + Send>>,
    waiters: Waiters,
    next: Mutex<u64>,
}
#[derive(Default)]
struct Relay(Mutex<Option<Arc<Link>>>);

static LAUNCHED: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new(); // (endpoint, token) of a helper we elevated ourselves

fn token() -> Result<String, String> {
    if let Some((_, t)) = LAUNCHED.get() {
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

/// Starts the privileged helper through the OS elevation mechanism (polkit `pkexec` on Linux, UAC on Windows).
/// Real mode is opt-in: it only happens when this process itself was started with VOIDFORGE_ALLOW_DESTRUCTIVE=1.
/// Returns ("unix:PATH" | "tcp:127.0.0.1:PORT", token).
fn launch_helper() -> Result<(String, String), String> {
    let token = rand_token()?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("no exe dir")?;
    let real = std::env::var("VOIDFORGE_ALLOW_DESTRUCTIVE").as_deref() == Ok("1");
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).map_err(|_| "no home directory")?;
    let out_root = std::path::Path::new(&home).join("VoidForge");
    std::fs::create_dir_all(&out_root).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::process::{Command, Stdio};
        let helper = ["voidforge-helper", "../lib/voidforge/voidforge-helper"].iter().map(|n| dir.join(n)).find(|p| p.exists()).ok_or("voidforge-helper not found next to the app")?;
        // real (not effective) uid/gid of the person running the app: the only user the helper will serve
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let field = |k: &str| status.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).unwrap_or("").to_string();
        let (uid, gid) = (field("Uid:"), field("Gid:"));
        if uid.is_empty() || uid == "0" {
            return Err("refusing to run the GUI as root: start it as your normal user".into());
        }
        let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
        let sock = format!("{rt}/voidforge-helper-{uid}.sock");
        let mut args = vec!["serve".to_string(), "--uid".into(), uid, "--gid".into(), gid, "--socket".into(), sock.clone(), "--audit-log".into(), "/var/log/voidforge/audit.jsonl".into(), "--output-root".into(), out_root.to_string_lossy().into_owned(), "--checkpoint-dir".into(), "/var/lib/voidforge/checkpoints".into()];
        if real {
            args.push("--allow-destructive".into());
        }
        let mut child = Command::new("pkexec").arg(std::fs::canonicalize(&helper).unwrap_or(helper)).args(&args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("cannot start pkexec: {e}"))?;
        writeln!(child.stdin.take().ok_or("no stdin")?, "{token}").map_err(|e| e.to_string())?;
        let mut out = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        let mut line = String::new();
        // the user may still be typing the password: wait up to 2 minutes
        out.read_line(&mut line).map_err(|e| e.to_string())?;
        if !line.starts_with("LISTENING ") {
            return Err("the helper did not start (authentication cancelled?)".into());
        }
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok((line.trim()["LISTENING ".len()..].to_string(), token))
    }
    #[cfg(windows)]
    {
        let helper = dir.join("voidforge-helper.exe");
        if !helper.exists() {
            return Err("voidforge-helper.exe not found next to the app".into());
        }
        let base = std::path::Path::new(&std::env::var("LOCALAPPDATA").map_err(|_| "no LOCALAPPDATA")?).join("VoidForge");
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
                    return Ok((l.trim()["LISTENING ".len()..].to_string(), token));
                }
            }
        }
        Err("the helper did not start (UAC cancelled?)".into())
    }
}

fn connect(app: &AppHandle) -> Result<Arc<Link>, String> {
    if std::env::var("VOIDFORGE_HELPER_SOCKET").is_err() && std::env::var("VOIDFORGE_HELPER_ADDR").is_err() && LAUNCHED.get().is_none() {
        let _ = LAUNCHED.set(launch_helper()?);
    }
    let (sock_env, addr_env) = match LAUNCHED.get() {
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
    });
    Ok(Arc::new(Link { writer: Mutex::new(writer), waiters, next: Mutex::new(1) }))
}

fn send(link: &Link, mut req: Value) -> Result<Value, String> {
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
    rx.recv_timeout(Duration::from_secs(120)).map_err(|_| "helper did not answer".to_string())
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

fn main() {
    tauri::Builder::default().manage(Relay::default()).invoke_handler(tauri::generate_handler![helper_call]).run(tauri::generate_context!()).expect("error while running VoidForge");
}
