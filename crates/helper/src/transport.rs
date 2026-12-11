//! Local transports. Linux/macOS: a Unix socket owned by the served user, 0600, with peer-credential check.
//! Windows: loopback TCP + the shared token (the token file / stdin hand-off is the secret). The protocol is identical.
use crate::server::{HelperConfig, Shared};
use std::io::BufReader;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const MAX_CONNECTIONS: usize = 4;

#[cfg(unix)]
pub fn peer_uid(s: &std::os::unix::net::UnixStream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let mut cred = libc::ucred {
        pid: 0,
        uid: u32::MAX,
        gid: u32::MAX,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let r = unsafe {
        libc::getsockopt(
            s.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    (r == 0).then_some(cred.uid)
}

#[cfg(unix)]
pub fn serve_unix(
    sh: Arc<Shared>,
    path: &std::path::Path,
    allowed_uid: u32,
    on_ready: impl FnOnce(),
) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    let _ = std::fs::remove_file(path);
    let l = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    let c =
        std::ffi::CString::new(std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str())).unwrap();
    unsafe { libc::chown(c.as_ptr(), allowed_uid, u32::MAX) };
    on_ready();
    let active = Arc::new(AtomicUsize::new(0));
    for conn in l.incoming() {
        let Ok(s) = conn else { continue };
        // the kernel tells us who is on the other end: nobody but the served user (or root) gets in
        match peer_uid(&s) {
            Some(u) if u == allowed_uid || u == 0 => {}
            other => {
                sh.audit(
                    None,
                    "ipc",
                    "connect",
                    "-",
                    "rejected",
                    serde_json::json!({ "peer_uid": other }),
                );
                continue;
            }
        }
        if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            active.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let (sh, active) = (sh.clone(), active.clone());
        std::thread::spawn(move || {
            let _ = s.set_read_timeout(Some(Duration::from_secs(600)));
            if let Ok(w) = s.try_clone() {
                sh.serve(BufReader::new(s), w);
            }
            active.fetch_sub(1, Ordering::SeqCst);
        });
    }
    Ok(())
}

/// Loopback TCP (Windows, and handy for tests). Only 127.0.0.1 is ever bound.
pub fn serve_tcp(
    sh: Arc<Shared>,
    on_ready: impl FnOnce(std::net::SocketAddr),
) -> std::io::Result<()> {
    let l = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    on_ready(l.local_addr()?);
    let active = Arc::new(AtomicUsize::new(0));
    for conn in l.incoming() {
        let Ok(s) = conn else { continue };
        if !s.peer_addr().map(|a| a.ip().is_loopback()).unwrap_or(false)
            || active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS
        {
            if s.peer_addr().map(|a| a.ip().is_loopback()).unwrap_or(false) {
                active.fetch_sub(1, Ordering::SeqCst);
            }
            continue;
        }
        let (sh, active) = (sh.clone(), active.clone());
        std::thread::spawn(move || {
            let _ = s.set_read_timeout(Some(Duration::from_secs(600)));
            if let Ok(w) = s.try_clone() {
                sh.serve(BufReader::new(s), w);
            }
            active.fetch_sub(1, Ordering::SeqCst);
        });
    }
    Ok(())
}

#[allow(dead_code)]
fn _unused(_: &HelperConfig) {}
