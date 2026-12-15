//! What happens to the new partitions once they are formatted: leave them as the OS wants, mount them for the
//! user, or make sure they stay unmounted. Linux builds `mount` commands (run by the privileged helper, with the
//! files owned by the person who asked); Windows decides whether the partitions get a drive letter.
use super::linux::{part_path, Cmd};
use super::plan::{FormatError, Fs, Resolved};
use crate::platform::CommandRunner;
use serde::Serialize;

/// The unprivileged person the volumes are mounted for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountAs {
    pub uid: u32,
    pub gid: u32,
    pub user: String,
}

impl MountAs {
    /// For the command line: the person behind `sudo` (SUDO_UID / SUDO_GID / SUDO_USER), else whoever is running it.
    pub fn from_env() -> MountAs {
        let num = |k: &str| {
            std::env::var(k)
                .ok()
                .and_then(|v| v.trim().parse::<u32>().ok())
        };
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let field = |k: &str| {
            status
                .lines()
                .find(|l| l.starts_with(k))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse::<u32>().ok())
        };
        let uid = num("SUDO_UID").or_else(|| field("Uid:")).unwrap_or(0);
        let gid = num("SUDO_GID").or_else(|| field("Gid:")).unwrap_or(uid);
        let user = std::env::var("SUDO_USER")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_default();
        MountAs { uid, gid, user }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum AfterFormat {
    /// Do nothing special (what the CLI always did): whatever the desktop's auto-mounter decides happens.
    #[default]
    Leave,
    /// Mount every new partition and hand it to `MountAs`.
    Mount(MountAs),
    /// The user asked not to mount: unmount what the auto-mounter may have mounted; no drive letters on Windows.
    KeepUnmounted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MountedVolume {
    pub partition: u32,
    pub device: String,
    /// Linux: the mount point. Windows: the drive letter (`E:\`).
    pub mountpoint: String,
    pub fs: String,
}

impl AfterFormat {
    pub fn assigns_letters(&self) -> bool {
        !matches!(self, AfterFormat::KeepUnmounted)
    }
}

fn run(runner: &dyn CommandRunner, c: &Cmd) -> Result<String, FormatError> {
    let args: Vec<&str> = c.args.iter().map(String::as_str).collect();
    runner
        .run(&c.program, &args, c.stdin.as_deref())
        .map_err(|e| FormatError::Tool {
            cmd: c.display(),
            stderr: e.to_string(),
        })
}

fn cmd(p: &str, a: &[&str]) -> Cmd {
    Cmd {
        program: p.into(),
        args: a.iter().map(|s| s.to_string()).collect(),
        stdin: None,
    }
}

/// Usernames are interpolated into a path: anything but the portable set falls back to the numeric uid.
fn safe_user(who: &MountAs) -> String {
    let ok = !who.user.is_empty()
        && who.user.len() <= 32
        && !who.user.starts_with(['-', '.'])
        && who
            .user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if ok {
        who.user.clone()
    } else {
        who.uid.to_string()
    }
}

/// `/run/media/<user>/<label>` (what file managers expect), or `partition<N>` for an unlabelled one.
pub fn mount_base(who: &MountAs, p: &Resolved) -> String {
    let name = p
        .spec
        .label
        .clone()
        .filter(|l| !l.is_empty())
        .map(|l| l.replace(' ', "_"))
        .unwrap_or_else(|| format!("partition{}", p.index));
    format!("/run/media/{}/{}", safe_user(who), name)
}

/// The `mount` invocations to try for one partition, most specific first (NTFS: in-kernel driver, then ntfs-3g).
pub fn mount_attempts(dev_part: &str, mp: &str, fs: Fs, who: &MountAs) -> Vec<Cmd> {
    let owner = format!("uid={},gid={},umask=022", who.uid, who.gid);
    let (types, opts): (&[&str], String) = match fs {
        Fs::Fat32 | Fs::Fat16 => (&["vfat"], format!("nosuid,nodev,flush,{owner}")),
        Fs::Exfat => (&["exfat"], format!("nosuid,nodev,{owner}")),
        Fs::Ntfs => (&["ntfs3", "ntfs-3g"], format!("nosuid,nodev,{owner}")),
        Fs::Ext4 => (&["ext4"], "nosuid,nodev".into()),
        Fs::Ext3 => (&["ext3"], "nosuid,nodev".into()),
        Fs::Xfs => (&["xfs"], "nosuid,nodev".into()),
        Fs::Btrfs => (&["btrfs"], "nosuid,nodev".into()),
        Fs::Swap => (&[], String::new()),
    };
    types
        .iter()
        .map(|t| cmd("mount", &["-t", t, "-o", &opts, dev_part, mp]))
        .collect()
}

/// Filesystems with Unix ownership need the root directory handed over after mounting (FAT/exFAT/NTFS use the mount options).
fn needs_chown(fs: Fs) -> bool {
    matches!(fs, Fs::Ext4 | Fs::Ext3 | Fs::Xfs | Fs::Btrfs)
}

/// Commands that would be run (dry-run report). Mount points are the first candidates; real runs pick a free one.
pub fn planned_commands(dev: &str, parts: &[Resolved], after: &AfterFormat) -> Vec<String> {
    match after {
        AfterFormat::Leave => vec![],
        AfterFormat::KeepUnmounted => vec!["(no mount: new volumes are left unmounted)".into()],
        AfterFormat::Mount(who) => parts
            .iter()
            .filter(|p| p.spec.fs != Fs::Swap)
            .flat_map(|p| {
                let mp = mount_base(who, p);
                let mut v = vec![format!("mkdir -p {mp}")];
                v.extend(
                    mount_attempts(&part_path(dev, p.index), &mp, p.spec.fs, who)
                        .first()
                        .map(Cmd::display),
                );
                v
            })
            .collect(),
    }
}

/// Linux, real mode, after the filesystems were created and verified.
pub fn apply_linux(
    runner: &dyn CommandRunner,
    dev: &str,
    parts: &[Resolved],
    after: &AfterFormat,
) -> Result<Vec<MountedVolume>, FormatError> {
    match after {
        AfterFormat::Leave => Ok(vec![]),
        AfterFormat::KeepUnmounted => {
            // a desktop auto-mounter may already have mounted the new volumes: put them back
            let _ = run(runner, &cmd("udevadm", &["settle"]));
            for p in parts.iter().filter(|p| p.spec.fs != Fs::Swap) {
                let path = part_path(dev, p.index);
                if let Ok(t) = run(
                    runner,
                    &cmd("findmnt", &["-rn", "-o", "TARGET", "-S", &path]),
                ) {
                    for target in t.lines().map(str::trim).filter(|l| !l.is_empty()) {
                        let _ = run(runner, &cmd("umount", &[target]));
                    }
                }
            }
            Ok(vec![])
        }
        AfterFormat::Mount(who) => {
            let _ = run(runner, &cmd("udevadm", &["settle"]));
            let mut out = vec![];
            for p in parts.iter().filter(|p| p.spec.fs != Fs::Swap) {
                let path = part_path(dev, p.index);
                // the auto-mounter may have got there first: take its mount point as it is
                if let Ok(t) = run(
                    runner,
                    &cmd("findmnt", &["-rn", "-o", "TARGET", "-S", &path]),
                ) {
                    if let Some(mp) = t.lines().map(str::trim).find(|l| !l.is_empty()) {
                        out.push(MountedVolume {
                            partition: p.index,
                            device: path,
                            mountpoint: mp.to_string(),
                            fs: format!("{:?}", p.spec.fs).to_lowercase(),
                        });
                        continue;
                    }
                }
                let base = mount_base(who, p);
                let mut mp = None;
                for n in 0..20 {
                    let cand = if n == 0 {
                        base.clone()
                    } else {
                        format!("{base}-{}", n + 1)
                    };
                    let busy = run(runner, &cmd("findmnt", &["-rn", "-M", &cand]))
                        .map(|o| !o.trim().is_empty())
                        .unwrap_or(false);
                    if !busy {
                        mp = Some(cand);
                        break;
                    }
                }
                let mp = mp.ok_or_else(|| FormatError::Tool {
                    cmd: "mount".into(),
                    stderr: format!("no free mount point under {base}"),
                })?;
                run(runner, &cmd("mkdir", &["-p", &mp]))?;
                // the helper runs with umask 077: without this the user could not even reach the mount point
                let user_dir = base
                    .rsplit_once('/')
                    .map(|(d, _)| d)
                    .unwrap_or("/run/media");
                run(runner, &cmd("chmod", &["755", "/run/media", user_dir]))?;
                let mut last = None;
                let mut mounted = false;
                for a in mount_attempts(&path, &mp, p.spec.fs, who) {
                    match run(runner, &a) {
                        Ok(_) => {
                            mounted = true;
                            break;
                        }
                        Err(e) => last = Some(e),
                    }
                }
                if !mounted {
                    // do not leave an empty directory behind
                    let _ = run(runner, &cmd("rmdir", &[&mp]));
                    return Err(last.unwrap_or(FormatError::Tool {
                        cmd: "mount".into(),
                        stderr: "no mount command for this filesystem".into(),
                    }));
                }
                if needs_chown(p.spec.fs) {
                    run(
                        runner,
                        &cmd("chown", &[&format!("{}:{}", who.uid, who.gid), &mp]),
                    )?;
                }
                out.push(MountedVolume {
                    partition: p.index,
                    device: path,
                    mountpoint: mp,
                    fs: format!("{:?}", p.spec.fs).to_lowercase(),
                });
            }
            Ok(out)
        }
    }
}
