//! Starts the privileged helper from the unprivileged GUI process (Unix).
//!
//! Two ways to obtain root, both explicit user acts:
//! * **polkit** (`pkexec`): the desktop's own authentication dialog; the token travels over a pipe.
//! * **sudo**: the GUI asks for the sudo password in its own dialog and pipes it to `sudo -S`. This is the fallback for
//!   sessions without a polkit agent (window managers, SSH/X forwarding...). The password is written once to sudo's stdin,
//!   never stored, logged or put on a command line, and the buffer is zeroed afterwards.
//!
//! The GUI process itself never becomes root; only the helper does.
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Polkit,
    Sudo,
}

impl Method {
    pub fn parse(s: &str) -> Option<Method> {
        match s {
            "polkit" => Some(Method::Polkit),
            "sudo" => Some(Method::Sudo),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Method::Polkit => "polkit",
            Method::Sudo => "sudo",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchError {
    /// The user closed the authentication dialog.
    Cancelled,
    WrongPassword,
    /// The account may not use sudo.
    NotAllowed,
    /// `pkexec` found no authentication agent in this session.
    NoAgent,
    /// A password is required for the sudo method.
    NeedPassword,
    ToolMissing(String),
    Timeout,
    Other(String),
}

impl LaunchError {
    /// Stable code for the GUI (translated there).
    pub fn code(&self) -> &'static str {
        match self {
            LaunchError::Cancelled => "cancelled",
            LaunchError::WrongPassword => "wrong_password",
            LaunchError::NotAllowed => "not_allowed",
            LaunchError::NoAgent => "no_agent",
            LaunchError::NeedPassword => "need_password",
            LaunchError::ToolMissing(_) => "tool_missing",
            LaunchError::Timeout => "timeout",
            LaunchError::Other(_) => "other",
        }
    }
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LaunchError::ToolMissing(t) => write!(f, "{}: {t} is not installed", self.code()),
            LaunchError::Other(m) => write!(f, "{}: {m}", self.code()),
            _ => write!(f, "{}", self.code()),
        }
    }
}

pub struct LaunchOpts {
    pub helper: PathBuf,
    pub uid: String,
    pub gid: String,
    pub socket: String,
    pub out_root: PathBuf,
    pub audit_log: String,
    pub checkpoint_dir: String,
    pub real: bool,
    /// Private (0700, user-owned) directory for the one-shot token file used by the sudo method.
    pub token_dir: PathBuf,
    pub pkexec_prog: String,
    pub sudo_prog: String,
    pub timeout: Duration,
}

impl LaunchOpts {
    pub fn helper_args(&self) -> Vec<String> {
        let mut a: Vec<String> = vec![
            "serve".into(),
            "--uid".into(),
            self.uid.clone(),
            "--gid".into(),
            self.gid.clone(),
            "--socket".into(),
            self.socket.clone(),
            "--audit-log".into(),
            self.audit_log.clone(),
            "--output-root".into(),
            self.out_root.to_string_lossy().into_owned(),
            "--checkpoint-dir".into(),
            self.checkpoint_dir.clone(),
        ];
        if self.real {
            a.push("--allow-destructive".into());
        }
        a
    }
}

/// Programs available for elevation on this machine.
pub fn available_methods() -> Vec<&'static str> {
    let mut v = vec![];
    for (m, prog) in [(Method::Polkit, "pkexec"), (Method::Sudo, "sudo")] {
        if which(prog) {
            v.push(m.name());
        }
    }
    v
}

fn which(prog: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(prog).is_file()))
        .unwrap_or(false)
        || ["/usr/bin", "/bin", "/usr/sbin"]
            .iter()
            .any(|d| Path::new(d).join(prog).is_file())
}

/// Overwrites a secret in place before it is dropped.
pub fn scrub(s: &mut String) {
    // SAFETY: zero bytes are valid UTF-8
    unsafe { s.as_bytes_mut().fill(0) };
    s.clear();
}

fn classify(method: Method, status: Option<i32>, stderr: &str) -> LaunchError {
    let e = stderr.to_ascii_lowercase();
    match method {
        Method::Polkit => {
            if e.contains("no authentication agent")
                || e.contains("authentication agent") && e.contains("not")
            {
                LaunchError::NoAgent
            } else if matches!(status, Some(126) | Some(127))
                || e.contains("dismissed")
                || e.contains("not authorized")
            {
                LaunchError::Cancelled
            } else {
                LaunchError::Other(stderr.trim().chars().take(200).collect())
            }
        }
        Method::Sudo => {
            if e.contains("not in the sudoers")
                || e.contains("is not allowed to")
                || e.contains("may not run sudo")
            {
                LaunchError::NotAllowed
            } else if e.contains("incorrect password")
                || e.contains("try again")
                || e.contains("no password was provided")
                || e.contains("authentication failure")
            {
                LaunchError::WrongPassword
            } else {
                LaunchError::Other(stderr.trim().chars().take(200).collect())
            }
        }
    }
}

fn spawn_reader<R: Read + Send + 'static>(r: R) -> std::sync::mpsc::Receiver<String> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for l in BufReader::new(r).lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    rx
}

/// Starts the helper as root and waits for its `LISTENING ...` announcement. Returns the address and the child handle
/// (the caller keeps it alive / reaps it).
pub fn launch(
    method: Method,
    password: Option<&mut String>,
    o: &LaunchOpts,
    token: &str,
) -> Result<(String, Child), LaunchError> {
    let prog = match method {
        Method::Polkit => &o.pkexec_prog,
        Method::Sudo => &o.sudo_prog,
    };
    if !which(prog) && !Path::new(prog).is_file() {
        return Err(LaunchError::ToolMissing(prog.clone()));
    }
    let mut token_file: Option<PathBuf> = None;
    let mut cmd = Command::new(prog);
    match method {
        Method::Polkit => {
            cmd.arg(&o.helper).args(o.helper_args());
        }
        Method::Sudo => {
            if password.is_none() {
                return Err(LaunchError::NeedPassword);
            }
            let mut rnd = [0u8; 8];
            getrandom::fill(&mut rnd).map_err(|e| LaunchError::Other(e.to_string()))?;
            let tf = o.token_dir.join(format!(
                "vf-token-{}",
                rnd.iter().map(|b| format!("{b:02x}")).collect::<String>()
            ));
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&tf)
                .map_err(|e| LaunchError::Other(format!("token file: {e}")))?;
            f.write_all(token.as_bytes())
                .map_err(|e| LaunchError::Other(e.to_string()))?;
            token_file = Some(tf.clone());
            // -S: password from stdin; -p "": no prompt text; -k: never reuse a cached ticket (the password is checked now)
            cmd.args(["-S", "-p", "", "-k", "--"])
                .arg(&o.helper)
                .args(o.helper_args())
                .arg("--token-file")
                .arg(&tf);
        }
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| {
        if let Some(t) = &token_file {
            let _ = std::fs::remove_file(t);
        }
        LaunchError::Other(format!("cannot start {prog}: {e}"))
    })?;
    {
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| LaunchError::Other("no stdin".into()))?;
        match method {
            Method::Polkit => {
                let _ = writeln!(stdin, "{token}");
            }
            Method::Sudo => {
                if let Some(pw) = password {
                    let _ = stdin.write_all(pw.as_bytes());
                    let _ = stdin.write_all(b"\n");
                    scrub(pw);
                }
            }
        }
        // dropping stdin closes it
    }
    let out = spawn_reader(
        child
            .stdout
            .take()
            .ok_or_else(|| LaunchError::Other("no stdout".into()))?,
    );
    let err = spawn_reader(
        child
            .stderr
            .take()
            .ok_or_else(|| LaunchError::Other("no stderr".into()))?,
    );
    let cleanup = |tf: &Option<PathBuf>| {
        if let Some(t) = tf {
            let _ = std::fs::remove_file(t);
        }
    };
    let started = std::time::Instant::now();
    loop {
        match out.recv_timeout(Duration::from_millis(100)) {
            Ok(line) if line.starts_with("LISTENING ") => {
                cleanup(&token_file);
                return Ok((line["LISTENING ".len()..].trim().to_string(), child));
            }
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => {
                if started.elapsed() > o.timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    cleanup(&token_file);
                    return Err(LaunchError::Timeout);
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                let status = child.wait().ok().and_then(|s| s.code());
                let mut text = String::new();
                while let Ok(l) = err.recv_timeout(Duration::from_millis(200)) {
                    text.push_str(&l);
                    text.push('\n');
                }
                cleanup(&token_file);
                return Err(classify(method, status, &text));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    // Writing a script and exec'ing it while another test thread forks can fail with ETXTBSY: serialise these tests.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    fn serial() -> std::sync::MutexGuard<'static, ()> {
        SERIAL.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    fn opts(d: &Path, sudo: &Path, pkexec: &Path, helper: &Path) -> LaunchOpts {
        LaunchOpts {
            helper: helper.into(),
            uid: "1000".into(),
            gid: "1000".into(),
            socket: "/run/user/1000/x.sock".into(),
            out_root: d.join("out"),
            audit_log: "/var/log/voidforge/audit.jsonl".into(),
            checkpoint_dir: "/var/lib/voidforge/ck".into(),
            real: false,
            token_dir: d.into(),
            pkexec_prog: pkexec.to_string_lossy().into(),
            sudo_prog: sudo.to_string_lossy().into(),
            timeout: Duration::from_secs(5),
        }
    }

    /// fake helper: announces itself, and dumps the token it was given so the test can check where it came from
    const HELPER: &str = r#"
tf=""; prev=""
for a in "$@"; do [ "$prev" = "--token-file" ] && tf="$a"; prev="$a"; done
if [ -n "$tf" ]; then tok=$(cat "$tf"); rm -f "$tf"; else read tok; fi
echo "$tok" > "$(dirname "$0")/token-seen"
echo "LISTENING unix:/run/user/1000/x.sock"
sleep 1
"#;
    /// fake sudo: reads the password from stdin like `sudo -S`, accepts only "secret", then runs the command
    const SUDO: &str = r#"
read pw
if [ "$pw" != "secret" ]; then echo "Sorry, try again." >&2; echo "sudo: 1 incorrect password attempt" >&2; exit 1; fi
while [ "$1" != "--" ]; do shift; done; shift
exec "$@" < /dev/null
"#;

    #[test]
    fn sudo_with_the_right_password_starts_the_helper_and_hands_over_the_token_privately() {
        let _g = serial();
        let d = tempfile::tempdir().unwrap();
        let (sudo, helper) = (
            script(d.path(), "sudo", SUDO),
            script(d.path(), "helper", HELPER),
        );
        let o = opts(d.path(), &sudo, Path::new("/nonexistent/pkexec"), &helper);
        let mut pw = "secret".to_string();
        let (addr, mut child) = launch(Method::Sudo, Some(&mut pw), &o, "tok123").expect("launch");
        assert_eq!(addr, "unix:/run/user/1000/x.sock");
        assert_eq!(
            std::fs::read_to_string(d.path().join("token-seen"))
                .unwrap()
                .trim(),
            "tok123"
        );
        assert!(pw.is_empty(), "password buffer is scrubbed");
        assert!(
            std::fs::read_dir(d.path()).unwrap().all(|e| !e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("vf-token-")),
            "token file removed"
        );
        let _ = child.kill();
    }

    #[test]
    fn wrong_sudo_password_is_reported_and_leaves_nothing_behind() {
        let _g = serial();
        let d = tempfile::tempdir().unwrap();
        let (sudo, helper) = (
            script(d.path(), "sudo", SUDO),
            script(d.path(), "helper", HELPER),
        );
        let o = opts(d.path(), &sudo, Path::new("/nonexistent/pkexec"), &helper);
        let mut pw = "nope".to_string();
        assert_eq!(
            launch(Method::Sudo, Some(&mut pw), &o, "tok").unwrap_err(),
            LaunchError::WrongPassword
        );
        assert!(pw.is_empty());
        assert!(!d.path().join("token-seen").exists(), "helper never ran");
        assert!(std::fs::read_dir(d.path()).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("vf-token-")));
    }

    #[test]
    fn sudo_needs_a_password_and_missing_tools_are_named() {
        let _g = serial();
        let d = tempfile::tempdir().unwrap();
        let (sudo, helper) = (
            script(d.path(), "sudo", SUDO),
            script(d.path(), "helper", HELPER),
        );
        let o = opts(d.path(), &sudo, Path::new("/nonexistent/pkexec"), &helper);
        assert_eq!(
            launch(Method::Sudo, None, &o, "t").unwrap_err(),
            LaunchError::NeedPassword
        );
        assert!(matches!(
            launch(Method::Polkit, None, &o, "t").unwrap_err(),
            LaunchError::ToolMissing(_)
        ));
    }

    #[test]
    fn polkit_passes_the_token_on_stdin_and_classifies_cancel_and_missing_agent() {
        let _g = serial();
        let d = tempfile::tempdir().unwrap();
        let helper = script(d.path(), "helper", HELPER);
        let ok = script(d.path(), "pkexec-ok", r#"exec "$@""#);
        let o = opts(d.path(), Path::new("/nonexistent/sudo"), &ok, &helper);
        let (addr, mut c) = launch(Method::Polkit, None, &o, "tokABC").unwrap();
        assert!(addr.starts_with("unix:"));
        assert_eq!(
            std::fs::read_to_string(d.path().join("token-seen"))
                .unwrap()
                .trim(),
            "tokABC"
        );
        let _ = c.kill();
        let cancelled = script(d.path(), "pkexec-cancel", "exit 126");
        assert_eq!(
            launch(
                Method::Polkit,
                None,
                &opts(d.path(), Path::new("/x"), &cancelled, &helper),
                "t"
            )
            .unwrap_err(),
            LaunchError::Cancelled
        );
        let noagent = script(
            d.path(),
            "pkexec-noagent",
            r#"echo "Error getting authority: No authentication agent found." >&2; exit 127"#,
        );
        assert_eq!(
            launch(
                Method::Polkit,
                None,
                &opts(d.path(), Path::new("/x"), &noagent, &helper),
                "t"
            )
            .unwrap_err(),
            LaunchError::NoAgent
        );
    }

    #[test]
    fn sudoers_refusal_is_not_a_wrong_password() {
        assert_eq!(
            classify(Method::Sudo, Some(1), "diseo is not in the sudoers file."),
            LaunchError::NotAllowed
        );
        assert_eq!(
            classify(Method::Sudo, Some(1), "sudo: no password was provided"),
            LaunchError::WrongPassword
        );
    }

    #[test]
    fn helper_arguments_carry_real_mode_only_when_asked() {
        let d = tempfile::tempdir().unwrap();
        let mut o = opts(d.path(), Path::new("s"), Path::new("p"), Path::new("h"));
        assert!(!o.helper_args().contains(&"--allow-destructive".to_string()));
        o.real = true;
        assert!(o.helper_args().contains(&"--allow-destructive".to_string()));
    }
}
