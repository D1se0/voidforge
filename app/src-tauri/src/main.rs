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

fn token() -> Result<String, String> {
    let f = std::env::var("VOIDFORGE_HELPER_TOKEN_FILE").map_err(|_| "VOIDFORGE_HELPER_TOKEN_FILE is not set".to_string())?;
    Ok(std::fs::read_to_string(f).map_err(|e| format!("cannot read helper token: {e}"))?.trim().to_string())
}

fn connect(app: &AppHandle) -> Result<Arc<Link>, String> {
    let (reader, writer): (Box<dyn std::io::Read + Send>, Box<dyn Write + Send>) = if let Ok(sock) = std::env::var("VOIDFORGE_HELPER_SOCKET") {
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
    } else if let Ok(addr) = std::env::var("VOIDFORGE_HELPER_ADDR") {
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
