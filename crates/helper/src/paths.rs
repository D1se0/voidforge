//! Where the privileged helper may write on behalf of the unprivileged client.
//! The helper runs as root/Administrator: a request must never be able to make it create files in
//! arbitrary places (`/etc/cron.d`, startup folders...). Output is confined to per-user "output roots".
use std::path::{Path, PathBuf};

pub fn canonical_roots(roots: &[PathBuf]) -> Vec<PathBuf> {
    roots.iter().filter_map(|r| r.canonicalize().ok()).collect()
}

/// Returns the (not yet created) absolute path if it lies strictly inside an output root and no component
/// below the root is a symlink.
pub fn resolve_output(raw: &str, roots: &[PathBuf]) -> Result<PathBuf, String> {
    let p = PathBuf::from(raw);
    let roots = canonical_roots(roots);
    let Some(root) = roots.iter().find(|r| p.starts_with(r)) else {
        return Err("path is outside the allowed output folders".into());
    };
    if p == *root {
        return Err("path must be a sub-folder or file inside the output folder".into());
    }
    let rel = p.strip_prefix(root).map_err(|e| e.to_string())?;
    let mut cur = root.clone();
    for c in rel.components() {
        match c {
            std::path::Component::Normal(n) => cur.push(n),
            _ => return Err("path contains '.' or '..'".into()),
        }
        match std::fs::symlink_metadata(&cur) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err("symbolic links are not followed".into())
            }
            Ok(_) | Err(_) => {}
        }
    }
    Ok(p)
}

/// Hands a created file/folder (and everything below it) to the unprivileged user.
#[cfg(unix)]
pub fn give_to_user(path: &Path, uid: Option<u32>, gid: Option<u32>) {
    let Some(uid) = uid else { return };
    use std::os::unix::ffi::OsStrExt;
    fn one(p: &Path, uid: u32, gid: u32) {
        if let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) {
            // lchown: never follow links planted inside the tree
            unsafe { libc::lchown(c.as_ptr(), uid, gid) };
        }
    }
    let gid = gid.unwrap_or(uid);
    one(path, uid, gid);
    if path.is_dir() {
        if let Ok(rd) = std::fs::read_dir(path) {
            for e in rd.flatten() {
                give_to_user(&e.path(), Some(uid), Some(gid));
            }
        }
    }
}
#[cfg(not(unix))]
pub fn give_to_user(_path: &Path, _uid: Option<u32>, _gid: Option<u32>) {}

/// An image the user may read: owned by them or world-readable (the helper must not read other users' files for them).
#[cfg(unix)]
pub fn user_can_read(path: &Path, uid: Option<u32>) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(m) = std::fs::metadata(path) else {
        return false;
    };
    if !m.is_file() {
        return false;
    }
    match uid {
        Some(u) => m.uid() == u || m.mode() & 0o004 != 0,
        None => true,
    }
}
#[cfg(not(unix))]
pub fn user_can_read(path: &Path, _uid: Option<u32>) -> bool {
    path.is_file()
}
