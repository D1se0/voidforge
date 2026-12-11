//! `voidforge-helper serve ...` (privileged) and `voidforge-helper call ...` (tiny test client).
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::time::Duration;
use voidforge_core::platform::{system_provider, SystemRunner};
use voidforge_core::safety::SafetyConfig;
use voidforge_helper::{HelperConfig, Services, Shared};

fn opt(a: &[String], n: &str) -> Option<String> {
    a.iter()
        .position(|x| x == n)
        .and_then(|i| a.get(i + 1))
        .cloned()
}
fn die(m: &str) -> ! {
    eprintln!("voidforge-helper: {m}");
    std::process::exit(1)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("serve") => serve(&a[1..]),
        Some("call") => call(&a[1..]),
        Some("audit-verify") => match a.get(1).map(|p| voidforge_core::audit::AuditLog::verify(std::path::Path::new(p))) {
            Some(Ok(n)) => println!("audit chain OK ({n} entries)"),
            Some(Err(e)) => die(&format!("audit chain BROKEN: {e}")),
            None => die("usage: voidforge-helper audit-verify FILE"),
        },
        _ => die("usage: voidforge-helper serve --uid N --audit-log F --output-root DIR [--socket PATH | --tcp] [--delay SECS]   (token on stdin)\n       voidforge-helper call (--socket PATH | --addr HOST:PORT) --token-file F 'json'..."),
    }
}

fn serve(a: &[String]) {
    #[cfg(unix)]
    unsafe {
        libc::umask(0o077); // audit log, checkpoints: root only; outputs are explicitly handed to the user
    }
    // The token arrives on stdin (never argv/env: those are readable by other local users).
    // --token-file F: used when stdin is not available (Windows UAC elevation); the file is read once and deleted.
    let mut token = String::new();
    if let Some(f) = opt(a, "--token-file") {
        token = std::fs::read_to_string(&f)
            .unwrap_or_else(|e| die(&format!("cannot read token file: {e}")));
        let _ = std::fs::remove_file(&f);
    } else {
        BufReader::new(std::io::stdin().take(1024))
            .read_line(&mut token)
            .ok();
    }
    let token = token.trim().to_string();
    // Real mode is opt-in per launch (pkexec/UAC strip the environment): default stays dry-run.
    if a.iter().any(|x| x == "--allow-destructive") {
        std::env::set_var("VOIDFORGE_ALLOW_DESTRUCTIVE", "1");
    }
    if let Some(l) = opt(a, "--test-devices") {
        std::env::set_var("VOIDFORGE_TEST_DEVICES", l);
    }
    let announce = opt(a, "--announce-file");
    let say = move |line: String| {
        // a hidden/elevated process may have no valid stdout: never panic on it, and write the announce file first
        if let Some(f) = &announce {
            let _ = std::fs::write(f, format!("{line}\n"));
        }
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }; // The destructive-mode switch is read from the helper's own environment (root / pkexec), not from the client.
    let safety = SafetyConfig::from_env();
    let audit =
        PathBuf::from(opt(a, "--audit-log").unwrap_or_else(|| die("--audit-log is required")));
    if let Some(parent) = audit.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(parent); // e.g. /var/log/voidforge (root-only thanks to umask 077)
    }
    let ckpt =
        PathBuf::from(opt(a, "--checkpoint-dir").unwrap_or_else(|| "voidforge-checkpoints".into()));
    let mut cfg = HelperConfig::new(safety, audit, token, ckpt);
    cfg.allow_shutdown = true;
    cfg.user_uid = opt(a, "--uid").and_then(|v| v.parse().ok());
    cfg.user_gid = opt(a, "--gid").and_then(|v| v.parse().ok());
    cfg.output_roots = a
        .windows(2)
        .filter(|w| w[0] == "--output-root")
        .map(|w| PathBuf::from(&w[1]))
        .collect();
    if cfg.output_roots.is_empty() {
        die("at least one --output-root is required (where recovered files / certificates may be written)");
    }
    if let Some(d) = opt(a, "--delay").and_then(|v| v.parse().ok()) {
        cfg.min_confirm_delay = Duration::from_secs(d);
    }
    if a.iter().any(|x| x == "--no-direct") {
        cfg.direct_io = false;
    }
    let svc = Services {
        provider: std::sync::Arc::new(system_provider),
        runner: std::sync::Arc::new(SystemRunner),
        os: if cfg!(windows) {
            voidforge_core::format::TargetOs::Windows
        } else {
            voidforge_core::format::TargetOs::Linux
        },
    };
    let uid = cfg.user_uid;
    let sh = Shared::new(cfg, svc).unwrap_or_else(|e| die(&e));
    #[cfg(unix)]
    if let Some(sock) = opt(a, "--socket") {
        let uid = uid.unwrap_or_else(|| die("--uid is required with --socket"));
        let p = PathBuf::from(&sock);
        voidforge_helper::transport::serve_unix(sh, &p, uid, || {
            say(format!("LISTENING unix:{sock}"))
        })
        .unwrap_or_else(|e| die(&e.to_string()));
        return;
    }
    let _ = uid;
    voidforge_helper::transport::serve_tcp(sh, |addr| {
        say(format!("LISTENING tcp:{addr}"));
        let _ = std::io::stdout().flush();
    })
    .unwrap_or_else(|e| die(&e.to_string()));
}

trait Conn: Read + Write {}
impl<T: Read + Write> Conn for T {}

/// Sends `hello` + the given request objects (each without "id"), prints every reply/event, waits for started jobs.
fn call(a: &[String]) {
    let token = std::fs::read_to_string(
        opt(a, "--token-file").unwrap_or_else(|| die("--token-file is required")),
    )
    .unwrap_or_else(|e| die(&e.to_string()))
    .trim()
    .to_string();
    let (r, mut w): (Box<dyn Read>, Box<dyn Conn>) = if let Some(s) = opt(a, "--socket") {
        #[cfg(unix)]
        {
            let c = std::os::unix::net::UnixStream::connect(s)
                .unwrap_or_else(|e| die(&format!("connect: {e}")));
            (Box::new(c.try_clone().unwrap()), Box::new(c))
        }
        #[cfg(not(unix))]
        {
            let _ = s;
            die("unix sockets are not available here")
        }
    } else {
        let c = std::net::TcpStream::connect(
            opt(a, "--addr").unwrap_or_else(|| die("--socket or --addr")),
        )
        .unwrap_or_else(|e| die(&format!("connect: {e}")));
        (Box::new(c.try_clone().unwrap()), Box::new(c))
    };
    let mut reader = BufReader::new(r);
    // requests come from the command line, or one per line from --script FILE (avoids shell quoting problems on Windows)
    let script_lines: Vec<String> = opt(a, "--script")
        .map(|f| {
            std::fs::read_to_string(f)
                .unwrap_or_else(|e| die(&e.to_string()))
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let mut last_confirm = String::new();
    let positional_cli: Vec<&String> = {
        let mut v = vec![];
        let mut i = 0;
        while i < a.len() {
            if a[i].starts_with("--") {
                i += 2;
            } else {
                v.push(&a[i]);
                i += 1;
            }
        }
        v
    };
    let positional: Vec<&String> = if script_lines.is_empty() {
        positional_cli
    } else {
        script_lines.iter().collect()
    };
    let mut id = 1u64;
    let hello = serde_json::json!({ "id": id, "op": "hello", "token": token, "client": "test-cli", "version": 1 });
    writeln!(w, "{hello}").ok();
    let mut jobs_open = 0i32;
    let mut pending_replies = 1;
    let mut sent = 0;
    let mut line = String::new();
    let mut exit = 0;
    loop {
        // send the next request once the previous reply arrived (keeps ordering simple)
        if pending_replies == 0 && sent < positional.len() {
            id += 1;
            let raw = positional[sent].replace("@CID@", &last_confirm);
            let mut v: serde_json::Value =
                serde_json::from_str(&raw).unwrap_or_else(|e| die(&format!("bad json: {e}")));
            if let Some(o) = v.as_object_mut() {
                if !o.contains_key("id") {
                    o.insert("id".into(), id.into());
                }
            }
            if v.get("sleep_secs").is_some() {
                std::thread::sleep(Duration::from_secs(v["sleep_secs"].as_u64().unwrap_or(0)));
                sent += 1;
                continue;
            }
            writeln!(w, "{v}").ok();
            sent += 1;
            pending_replies += 1;
        }
        if pending_replies == 0 && jobs_open == 0 && sent >= positional.len() {
            break;
        }
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        println!("{}", line.trim_end());
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if let Some(c) = v["result"]["confirm_id"].as_str() {
            last_confirm = c.to_string();
        }
        if v.get("event").and_then(|e| e.as_str()) == Some("job_done") {
            jobs_open -= 1;
            if v["status"] == "failed" {
                exit = 3;
            }
        } else if v.get("event").is_none() {
            pending_replies -= 1;
            if v["ok"] == false {
                exit = 2;
            }
            if v["result"].get("job_id").is_some() {
                jobs_open += 1;
            }
        }
    }
    std::process::exit(exit);
}
