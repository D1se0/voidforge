//! Where the privileged helper may write on behalf of the unprivileged client.
//! The helper runs as root/Administrator: a request must never be able to make it create files in
//! arbitrary places (`/etc/cron.d`, startup folders...). Output is confined to per-user "output roots".
use std::path::{Path, PathBuf};

/// `\\?\C:\x` -> `C:\x` (Windows `canonicalize` returns verbatim paths, which never `starts_with` a normal path).
fn plain(p: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let s = p.to_string_lossy().into_owned();
        if let Some(r) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{r}"));
        }
        if let Some(r) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(r);
        }
    }
    p
}

pub fn canonical_roots(roots: &[PathBuf]) -> Vec<PathBuf> {
    roots
        .iter()
        .filter_map(|r| r.canonicalize().ok())
        .map(plain)
        .collect()
}

/// Canonical form of `p` even if its tail does not exist yet: the longest existing ancestor is canonicalised (this
/// resolves `..`, symlinks, 8.3 short names and the verbatim prefix) and the remaining components are appended as is.
fn canonical_prefix(p: &Path) -> PathBuf {
    let mut tail: Vec<std::ffi::OsString> = vec![];
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(c) = cur.canonicalize() {
            let mut out = plain(c);
            for t in tail.iter().rev() {
                out.push(t);
            }
            return out;
        }
        match (cur.file_name().map(|n| n.to_os_string()), cur.parent()) {
            (Some(n), Some(par)) => {
                tail.push(n);
                cur = par.to_path_buf();
            }
            _ => return p.to_path_buf(),
        }
    }
}

#[cfg(windows)]
fn under(p: &Path, root: &Path) -> bool {
    // NTFS paths are case-insensitive
    let lc = |x: &Path| PathBuf::from(x.to_string_lossy().to_lowercase());
    lc(p).starts_with(lc(root))
}
#[cfg(not(windows))]
fn under(p: &Path, root: &Path) -> bool {
    p.starts_with(root)
}

/// Returns the (not yet created) absolute path if it lies strictly inside an output root and no component
/// below the root is a symlink.
pub fn resolve_output(raw: &str, roots: &[PathBuf]) -> Result<PathBuf, String> {
    // components with `..` are refused before any normalisation could hide them
    if Path::new(raw).components().any(|c| {
        matches!(
            c,
            std::path::Component::ParentDir | std::path::Component::CurDir
        )
    }) {
        return Err("path contains '.' or '..'".into());
    }
    let p = canonical_prefix(Path::new(raw));
    let roots = canonical_roots(roots);
    let Some(root) = roots.iter().find(|r| under(&p, r)) else {
        return Err("path is outside the allowed output folders".into());
    };
    if p.components().count() == root.components().count() {
        return Err("path must be a sub-folder or file inside the output folder".into());
    }
    let rel: PathBuf = p.components().skip(root.components().count()).collect();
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

/// Login name of a uid (`getpwuid_r`); empty when it is unknown.
#[cfg(unix)]
pub fn user_name(uid: u32) -> String {
    let mut buf = vec![0u8; 4096];
    let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
    let mut res: *mut libc::passwd = std::ptr::null_mut();
    let rc = unsafe {
        libc::getpwuid_r(
            uid,
            &mut pwd,
            buf.as_mut_ptr() as *mut _,
            buf.len(),
            &mut res,
        )
    };
    if rc != 0 || res.is_null() {
        return String::new();
    }
    unsafe { std::ffi::CStr::from_ptr(pwd.pw_name) }
        .to_string_lossy()
        .into_owned()
}
#[cfg(not(unix))]
pub fn user_name(_uid: u32) -> String {
    String::new()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_nested_new_paths_and_mixed_separators_rejects_escapes() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("VoidForge");
        std::fs::create_dir_all(&root).unwrap();
        let roots = vec![root.clone()];
        // GUI builds "<root>/sessions/x.json" with forward slashes even on Windows
        let ok = format!("{}/sessions/a-1.json", root.display());
        assert!(
            resolve_output(&ok, &roots).is_ok(),
            "{:?}",
            resolve_output(&ok, &roots)
        );
        assert!(resolve_output(&format!("{}/recovered-DISK-1", root.display()), &roots).is_ok());
        assert!(resolve_output(&root.display().to_string(), &roots).is_err());
        assert!(resolve_output(&format!("{}/../evil", root.display()), &roots).is_err());
        assert!(resolve_output(&d.path().join("other").display().to_string(), &roots).is_err());
        // sibling with the same prefix is not inside
        assert!(resolve_output(&format!("{}2/x", root.display()), &roots).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlinks_below_the_root() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("out");
        std::fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::symlink("/etc", root.join("link")).unwrap();
        assert!(resolve_output(
            &format!("{}/link/x", root.display()),
            std::slice::from_ref(&root)
        )
        .is_err());
    }
}
