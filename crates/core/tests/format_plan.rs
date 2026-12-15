use std::cell::RefCell;
use voidforge_core::device::DeviceError;
use voidforge_core::format::linux::*;
use voidforge_core::format::*;
use voidforge_core::mock::test_disk;
use voidforge_core::platform::CommandRunner;
use voidforge_core::safety::*;

const GIB: u64 = 1 << 30;
fn gpt(parts: Vec<PartSpec>) -> FormatPlan {
    FormatPlan::new(TableKind::Gpt, parts)
}
fn p(fs: Fs, mib: Option<u64>, l: Option<&str>) -> PartSpec {
    PartSpec::new(fs, mib, l)
}
fn err(plan: &FormatPlan, disk: u64) -> String {
    plan.resolve(disk, TargetOs::Linux).unwrap_err().to_string()
}

#[test]
fn geometry_is_1mib_aligned_and_fills_the_disk() {
    let r = gpt(vec![
        p(Fs::Fat32, Some(100), Some("EFI")),
        p(Fs::Ext4, None, Some("root")),
    ])
    .resolve(10 * GIB, TargetOs::Linux)
    .unwrap();
    assert_eq!(r[0].start_bytes, MIB);
    assert_eq!(r[0].size_bytes, 100 * MIB);
    assert_eq!(r[1].start_bytes, 101 * MIB);
    assert_eq!(
        r[1].start_bytes + r[1].size_bytes,
        10 * GIB - MIB,
        "GPT leaves 1 MiB for the backup header"
    );
    let m = FormatPlan::new(TableKind::Mbr, vec![p(Fs::Ext4, None, None)])
        .resolve(10 * GIB + 12345, TargetOs::Linux)
        .unwrap();
    assert_eq!((m[0].start_bytes + m[0].size_bytes) % MIB, 0);
}

#[test]
fn validation_rules() {
    let d = 10 * GIB;
    assert!(err(
        &gpt(vec![p(Fs::Ext4, None, None), p(Fs::Ext4, Some(10), None)]),
        d
    )
    .contains("only the last"));
    assert!(err(&gpt(vec![p(Fs::Ext4, Some(20 * 1024), None)]), d).contains("does not fit"));
    assert!(err(&gpt(vec![p(Fs::Xfs, Some(100), None)]), d).contains("at least 300"));
    assert!(err(&gpt(vec![p(Fs::Fat16, Some(5000), None)]), d).contains("at most 4096"));
    assert!(err(&gpt(vec![p(Fs::Ext4, Some(0), None)]), d).contains("> 0"));
    let five = FormatPlan::new(
        TableKind::Mbr,
        (0..5).map(|_| p(Fs::Ext4, Some(20), None)).collect(),
    );
    assert!(err(&five, d).contains("at most 4"));
    let big = FormatPlan::new(TableKind::Mbr, vec![p(Fs::Ext4, None, None)]);
    assert!(err(&big, 3 * 1024 * GIB).contains("2 TiB"));
    assert!(gpt(vec![p(Fs::Ext4, None, None)])
        .resolve(3 * 1024 * GIB, TargetOs::Linux)
        .is_ok());
    let mut c = p(Fs::Ext4, None, None);
    c.cluster_kib = Some(3);
    assert!(err(&gpt(vec![c]), d).contains("cluster"));
    let mut c = p(Fs::Btrfs, None, None);
    c.cluster_kib = Some(4);
    assert!(err(&gpt(vec![c]), d).contains("cluster"));
    let mut b = p(Fs::Ext4, None, None);
    b.boot = true;
    assert!(err(&gpt(vec![b]), d).contains("boot flag"));
}

#[test]
fn labels_are_sanitised() {
    for bad in [
        "a;b", "x'y", "$(rm)", "a\nb", "-x", " lead", "tail ", "", "a|b", "q\"q", "`id`", "é",
    ] {
        assert!(
            gpt(vec![p(Fs::Ext4, None, Some(bad))])
                .resolve(GIB, TargetOs::Linux)
                .is_err(),
            "{bad:?}"
        );
    }
    assert!(gpt(vec![p(Fs::Ext4, None, Some("My Disk_1-a.b"))])
        .resolve(GIB, TargetOs::Linux)
        .is_ok());
    assert!(err(
        &gpt(vec![p(Fs::Xfs, Some(400), Some("thirteenchars"))]),
        GIB
    )
    .contains("longer than 12"));
    assert!(err(
        &gpt(vec![p(Fs::Fat32, Some(100), Some("twelve chars"))]),
        GIB
    )
    .contains("longer than 11"));
}

#[test]
fn windows_limits() {
    let w = |plan: &FormatPlan, d| plan.resolve(d, TargetOs::Windows);
    assert!(matches!(
        w(&gpt(vec![p(Fs::Ext4, None, None)]), GIB),
        Err(FormatError::Unsupported { .. })
    ));
    assert!(matches!(
        w(&gpt(vec![p(Fs::Btrfs, None, None)]), GIB),
        Err(FormatError::Unsupported { .. })
    ));
    assert!(
        w(&gpt(vec![p(Fs::Fat32, None, None)]), 64 * GIB).is_err(),
        "FAT32 > 32 GiB"
    );
    assert!(w(&gpt(vec![p(Fs::Ntfs, None, None)]), 64 * GIB).is_ok());
}

#[test]
fn templates_and_part_parser() {
    for t in [
        "usb-universal",
        "linux-disk",
        "windows-disk",
        "bootable-usb",
    ] {
        let plan = template(t).unwrap();
        assert!(plan.resolve(8 * GIB, TargetOs::Linux).is_ok(), "{t}");
    }
    assert_eq!(
        template("usb-universal").unwrap().partitions[0].fs,
        Fs::Exfat
    );
    assert_eq!(template("bootable-usb").unwrap().table, TableKind::Mbr);
    assert!(template("nope").is_none());
    let s = parse_part("ext4:512:data:cluster=4").unwrap();
    assert_eq!(
        (s.fs, s.size_mib, s.label.as_deref(), s.cluster_kib),
        (Fs::Ext4, Some(512), Some("data"), Some(4))
    );
    let s = parse_part("fat32:rest:BOOT:boot").unwrap();
    assert!(s.boot && s.size_mib.is_none());
    assert!(parse_part("zfs:1").is_err() && parse_part("ext4:abc").is_err());
}

#[test]
fn editor_operations() {
    let mut plan = gpt(vec![p(Fs::Ext4, Some(100), None)]);
    plan.add(p(Fs::Swap, None, None));
    plan.resize(0, Some(200)).unwrap();
    assert_eq!(plan.partitions[0].size_mib, Some(200));
    assert_eq!(plan.remove(1).unwrap().fs, Fs::Swap);
    assert!(plan.remove(5).is_err() && plan.resize(9, None).is_err());
}

#[test]
fn sfdisk_script_exact() {
    let plan = FormatPlan::new(
        TableKind::Mbr,
        vec![
            {
                let mut b = p(Fs::Fat32, Some(100), Some("BOOT"));
                b.boot = true;
                b
            },
            p(Fs::Ext4, None, None),
        ],
    );
    let r = plan.resolve(GIB, TargetOs::Linux).unwrap();
    assert_eq!(sfdisk_script(TableKind::Mbr, &r), "label: dos\nunit: sectors\n\nstart=2048, size=204800, type=0c, bootable\nstart=206848, size=1890304, type=83\n");
    let g = gpt(vec![
        p(Fs::Fat32, Some(100), Some("EFI")),
        p(Fs::Swap, Some(64), None),
        p(Fs::Ntfs, None, Some("Data")),
    ]);
    let mut g = g;
    g.partitions[0].boot = true;
    let s = sfdisk_script(TableKind::Gpt, &g.resolve(GIB, TargetOs::Linux).unwrap());
    assert!(
        s.starts_with("label: gpt")
            && s.contains("C12A7328-F81F-11D2-BA4B-00A0C93EC93B, name=\"EFI\"")
            && s.contains("0657FD6D")
            && s.contains("EBD0A0A2")
    );
}

#[test]
fn mkfs_command_lines() {
    let mk = |fs, label: Option<&str>, k: Option<u32>, quick| {
        let mut s = p(fs, Some(500), label);
        s.cluster_kib = k;
        let r = gpt(vec![s]).resolve(GIB, TargetOs::Linux).unwrap();
        mkfs("/dev/sdb", &r[0], quick).display()
    };
    assert_eq!(
        mk(Fs::Ext4, Some("data"), Some(4), true),
        "mkfs.ext4 -F -q -b 4096 -L data /dev/sdb1"
    );
    assert!(mk(Fs::Ext4, None, None, false).contains("lazy_itable_init=0"));
    assert_eq!(
        mk(Fs::Xfs, Some("x"), None, true),
        "mkfs.xfs -f -q -L x /dev/sdb1"
    );
    assert_eq!(
        mk(Fs::Btrfs, Some("b"), None, true),
        "mkfs.btrfs -f -L b /dev/sdb1"
    );
    assert_eq!(
        mk(Fs::Ntfs, Some("n"), Some(8), true),
        "mkfs.ntfs -F -Q -c 8192 -L n /dev/sdb1"
    );
    assert_eq!(mk(Fs::Ntfs, None, None, false), "mkfs.ntfs -F /dev/sdb1");
    assert_eq!(
        mk(Fs::Exfat, Some("e"), None, false),
        "mkfs.exfat -f -L e /dev/sdb1"
    );
    assert_eq!(
        mk(Fs::Fat32, Some("boot"), Some(4), true),
        "mkfs.vfat -F 32 -s 8 -n BOOT /dev/sdb1"
    );
    assert_eq!(mk(Fs::Fat16, None, None, true), "mkfs.vfat -F 16 /dev/sdb1");
    assert_eq!(
        mk(Fs::Swap, Some("sw"), None, true),
        "mkswap -L sw /dev/sdb1"
    );
    assert_eq!(mk(Fs::Ext3, None, None, true), "mkfs.ext3 -F -q /dev/sdb1");
}

#[test]
fn partition_paths() {
    assert_eq!(part_path("/dev/sdb", 2), "/dev/sdb2");
    assert_eq!(part_path("/dev/nvme0n1", 1), "/dev/nvme0n1p1");
    assert_eq!(part_path("/dev/loop3", 1), "/dev/loop3p1");
    assert_eq!(part_path("/dev/mmcblk0", 4), "/dev/mmcblk0p4");
}

#[test]
fn blkid_parsing_and_checks() {
    let m = parse_blkid_export("DEVNAME=/dev/sdb1\nLABEL=BOOT\nTYPE=vfat\nVERSION=FAT32\n");
    let r = gpt(vec![{
        let mut s = p(Fs::Fat32, Some(100), Some("boot"));
        s.boot = false;
        s
    }])
    .resolve(GIB, TargetOs::Linux)
    .unwrap();
    assert!(
        check_blkid(&r[0], &m).is_empty(),
        "label compare is case-insensitive for FAT"
    );
    let wrong = parse_blkid_export("TYPE=ext4\nLABEL=other\n");
    assert_eq!(check_blkid(&r[0], &wrong).len(), 3);
}

#[test]
fn windows_script_is_injection_safe_and_correct() {
    let mut plan = gpt(vec![
        p(Fs::Ntfs, Some(1000), Some("Data 1")),
        p(Fs::Exfat, None, Some("USB")),
    ]);
    plan.quick = false;
    let parts = plan.resolve(20 * GIB, TargetOs::Windows).unwrap();
    let s = voidforge_core::format::windows::script(1, &plan, &parts);
    assert!(
        s.contains("Get-Disk -Number 1")
            && s.contains("IsBoot -or $d.IsSystem")
            && s.contains("throw 'refusing: system disk'")
    );
    assert!(s.contains("Initialize-Disk -Number 1 -PartitionStyle GPT"));
    assert!(s.contains("New-Partition -DiskNumber 1 -Size 1048576000 -AssignDriveLetter"));
    assert!(
        s.contains("-UseMaximumSize")
            && s.contains("-NewFileSystemLabel 'Data 1'")
            && s.contains("-FileSystem exFAT")
            && s.contains("-Full")
    );
    // labels only ever appear inside single quotes, and valid_label() forbids quotes entirely
    assert_eq!(s.matches("-NewFileSystemLabel '").count(), 2);
}

#[test]
fn check_windows_output() {
    let plan = gpt(vec![
        p(Fs::Ntfs, Some(100), Some("Data")),
        p(Fs::Exfat, None, Some("USB")),
    ]);
    let parts = plan.resolve(20 * GIB, TargetOs::Windows).unwrap();
    let good = r#"[{"Index":1,"Offset":16384,"Size":16759808,"Type":"Reserved","FileSystem":"","Label":""},{"Index":2,"Offset":16777216,"Size":104857600,"Type":"Basic","FileSystem":"NTFS","Label":"Data"},{"Index":3,"Offset":121634816,"Size":1,"Type":"Basic","FileSystem":"exFAT","Label":"USB"}]"#;
    assert!(
        check_windows(&parts, good).is_empty(),
        "{:?}",
        check_windows(&parts, good)
    );
    assert!(!check_windows(&parts, "garbage").is_empty());
    assert!(!check_windows(&parts, &good.replace("exFAT", "NTFS")).is_empty());
}

// ---- apply() with a recording fake runner ----
struct Fake(RefCell<Vec<String>>, Option<&'static str>);
impl CommandRunner for Fake {
    fn run(&self, prog: &str, args: &[&str], stdin: Option<&str>) -> Result<String, DeviceError> {
        self.0.borrow_mut().push(format!(
            "{prog} {}{}",
            args.join(" "),
            stdin
                .map(|s| format!(" <<{}", s.lines().count()))
                .unwrap_or_default()
        ));
        if self.1 == Some(prog) {
            return Err(DeviceError::Enumeration("boom".into()));
        }
        Ok(if prog == "blkid" {
            "TYPE=ext4\nLABEL=data\n".into()
        } else {
            String::new()
        })
    }
}
fn fmt_auth(real: bool) -> (voidforge_core::device::DeviceInfo, Authorization) {
    let d = test_disk();
    let g = Guard::new(SafetyConfig::from_values(
        if real { Some("1") } else { None },
        None,
    ));
    let a = g
        .authorize(
            &d,
            Operation::Format,
            Caller::Gui,
            &Confirmation {
                acknowledged: true,
                typed_id: d.id.clone(),
            },
        )
        .unwrap();
    (d, a)
}

#[test]
fn apply_dry_run_runs_nothing() {
    let (d, a) = fmt_auth(false);
    let f = Fake(RefCell::new(vec![]), None);
    let r = apply(
        &f,
        &a,
        &d,
        &gpt(vec![p(Fs::Ext4, None, Some("data"))]),
        TargetOs::Linux,
        false,
        &mut || panic!("no zero fill in dry-run"),
    )
    .unwrap();
    assert!(r.dry_run && f.0.borrow().is_empty() && r.commands.len() == 3);
}

#[test]
fn apply_real_runs_sequence_and_verifies() {
    let (d, a) = fmt_auth(true);
    let f = Fake(RefCell::new(vec![]), None);
    let r = apply(
        &f,
        &a,
        &d,
        &gpt(vec![p(Fs::Ext4, None, Some("data"))]),
        TargetOs::Linux,
        false,
        &mut || Ok(()),
    )
    .unwrap();
    let log = f.0.borrow();
    assert!(
        log[0].starts_with("sfdisk --wipe always") && log[0].ends_with("<<4"),
        "{log:?}"
    );
    assert_eq!(log[1], "udevadm settle");
    assert!(log[2].starts_with("mkfs.ext4") && log[3].starts_with("blkid -p -o export /dev/sdb1"));
    assert!(r.verified && !r.dry_run);
}

#[test]
fn apply_reports_mismatch_tool_errors_and_full_format_zeroing() {
    let (d, a) = fmt_auth(true);
    let f = Fake(RefCell::new(vec![]), None);
    let r = apply(
        &f,
        &a,
        &d,
        &gpt(vec![p(Fs::Xfs, Some(400), None)]),
        TargetOs::Linux,
        false,
        &mut || Ok(()),
    )
    .unwrap();
    assert!(
        !r.verified && r.mismatches[0].contains("TYPE"),
        "fake blkid says ext4"
    );
    let f = Fake(RefCell::new(vec![]), Some("mkfs.ext4"));
    let e = apply(
        &f,
        &a,
        &d,
        &gpt(vec![p(Fs::Ext4, None, None)]),
        TargetOs::Linux,
        false,
        &mut || Ok(()),
    )
    .unwrap_err();
    assert!(
        matches!(e, FormatError::Tool { ref cmd, ref stderr } if cmd.starts_with("mkfs.ext4") && stderr.contains("boom"))
    );
    let mut zeroed = 0;
    let mut full = gpt(vec![p(Fs::Ext4, None, None)]);
    full.quick = false;
    apply(
        &Fake(RefCell::new(vec![]), None),
        &a,
        &d,
        &full,
        TargetOs::Linux,
        false,
        &mut || {
            zeroed += 1;
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(zeroed, 1);
    let f = Fake(RefCell::new(vec![]), None);
    assert!(
        apply(&f, &a, &d, &full, TargetOs::Linux, false, &mut || Err(
            "disk error".into()
        ))
        .is_err()
    );
    assert!(
        f.0.borrow().is_empty(),
        "nothing runs if the zero fill fails"
    );
}

#[test]
fn apply_refuses_wrong_authorization() {
    let (d, mut a) = fmt_auth(true);
    a.operation = Operation::Wipe;
    let f = Fake(RefCell::new(vec![]), None);
    assert!(matches!(
        apply(
            &f,
            &a,
            &d,
            &gpt(vec![]),
            TargetOs::Linux,
            false,
            &mut || Ok(())
        ),
        Err(FormatError::NotAuthorized(_))
    ));
    let (mut d2, a2) = fmt_auth(true);
    d2.path = "/dev/sdz".into();
    assert!(matches!(
        apply(
            &f,
            &a2,
            &d2,
            &gpt(vec![]),
            TargetOs::Linux,
            false,
            &mut || Ok(())
        ),
        Err(FormatError::NotAuthorized(_))
    ));
    assert!(f.0.borrow().is_empty());
}

mod props {
    use super::*;
    use proptest::prelude::*;
    proptest! {
        #[test]
        fn resolved_partitions_are_aligned_ordered_and_inside_the_disk(
            sizes in proptest::collection::vec(16u64..4000, 0..4), rest in any::<bool>(), disk_mib in 100u64..200_000, gptt in any::<bool>()
        ) {
            let mut parts: Vec<PartSpec> = sizes.iter().map(|s| p(Fs::Ext4, Some(*s), None)).collect();
            if rest { parts.push(p(Fs::Ext4, None, None)); }
            let plan = FormatPlan::new(if gptt { TableKind::Gpt } else { TableKind::Mbr }, parts);
            let disk = disk_mib * MIB + 777;
            if let Ok(r) = plan.resolve(disk, TargetOs::Linux) {
                let mut prev_end = MIB;
                for x in &r {
                    prop_assert_eq!(x.start_bytes % MIB, 0);
                    prop_assert_eq!(x.size_bytes % MIB, 0);
                    prop_assert!(x.start_bytes >= prev_end);
                    prev_end = x.start_bytes + x.size_bytes;
                }
                prop_assert!(prev_end <= disk);
            }
        }
        #[test]
        fn arbitrary_labels_never_panic_and_only_safe_ones_pass(l in ".{0,30}") {
            let ok = valid_label(&l);
            if ok { prop_assert!(l.chars().all(|c| c.is_ascii_alphanumeric() || " _-.".contains(c))); }
            let _ = gpt(vec![p(Fs::Ext4, None, Some(&l))]).resolve(GIB, TargetOs::Linux);
        }
    }
}

// ---- mounting after the format ----
use voidforge_core::format::{apply_then, AfterFormat, MountAs};

/// Fake that answers `findmnt` from a script and records everything else.
struct MFake {
    log: RefCell<Vec<String>>,
    /// (program, first arg, error?) – fails the call when program+first arg match
    fail: Vec<(&'static str, &'static str)>,
    /// output of `findmnt -S <part>` (an auto-mounter got there first)
    auto: Option<&'static str>,
}
impl MFake {
    /// What blkid would report for `path`, derived from the mkfs command that formatted it.
    fn blkid_for(&self, path: &str) -> String {
        let log = self.log.borrow();
        let Some(l) = log
            .iter()
            .rev()
            .find(|l| (l.starts_with("mkfs.") || l.starts_with("mkswap")) && l.ends_with(path))
        else {
            return String::new();
        };
        let words: Vec<&str> = l.split_whitespace().collect();
        let after = |flag: &str| {
            words
                .iter()
                .position(|w| *w == flag)
                .and_then(|i| words.get(i + 1))
                .copied()
        };
        let (ty, ver) = match words[0] {
            "mkfs.vfat" if after("-F") == Some("32") => ("vfat", "FAT32"),
            "mkfs.vfat" => ("vfat", "FAT16"),
            "mkswap" => ("swap", ""),
            w => (w.trim_start_matches("mkfs."), ""),
        };
        let mut o = format!("TYPE={ty}\n");
        if !ver.is_empty() {
            o += &format!("VERSION={ver}\n");
        }
        if let Some(lab) = after("-L").or(after("-n")) {
            o += &format!("LABEL={lab}\n");
        }
        o
    }
}
impl CommandRunner for MFake {
    fn run(&self, prog: &str, args: &[&str], _stdin: Option<&str>) -> Result<String, DeviceError> {
        self.log
            .borrow_mut()
            .push(format!("{prog} {}", args.join(" ")));
        if self
            .fail
            .iter()
            .any(|(p, a)| *p == prog && args.contains(a))
        {
            return Err(DeviceError::Enumeration("boom".into()));
        }
        Ok(match prog {
            "blkid" => self.blkid_for(args.last().copied().unwrap_or("")),
            "findmnt" if args.contains(&"-S") => self.auto.unwrap_or("").to_string(),
            _ => String::new(),
        })
    }
}
fn who() -> MountAs {
    MountAs {
        uid: 1000,
        gid: 1000,
        user: "diseo".into(),
    }
}
fn run_after(
    f: &MFake,
    plan: &FormatPlan,
    after: &AfterFormat,
) -> voidforge_core::format::FormatReport {
    let (d, a) = fmt_auth(true);
    apply_then(
        f,
        &a,
        &d,
        plan,
        TargetOs::Linux,
        false,
        &mut || Ok(()),
        after,
    )
    .unwrap()
}

#[test]
fn mount_ext4_for_the_user_and_hand_over_the_root_dir() {
    let f = MFake {
        log: RefCell::new(vec![]),
        fail: vec![],
        auto: None,
    };
    let r = run_after(
        &f,
        &gpt(vec![p(Fs::Ext4, None, Some("data"))]),
        &AfterFormat::Mount(who()),
    );
    let log = f.log.borrow();
    let mount = log
        .iter()
        .position(|l| l.starts_with("mount "))
        .expect("mounted");
    assert!(
        log[mount].contains("-t ext4")
            && log[mount].contains("nosuid,nodev")
            && log[mount].ends_with("/dev/sdb1 /run/media/diseo/data"),
        "{}",
        log[mount]
    );
    assert!(log.iter().any(|l| l == "mkdir -p /run/media/diseo/data"));
    assert!(
        log.iter()
            .any(|l| l == "chmod 755 /run/media /run/media/diseo"),
        "the parent folders must be reachable by the user (the helper runs with umask 077)"
    );
    assert!(
        log.iter()
            .any(|l| l == "chown 1000:1000 /run/media/diseo/data"),
        "ext4 keeps Unix ownership"
    );
    assert_eq!(r.mounted.len(), 1);
    assert_eq!(r.mounted[0].mountpoint, "/run/media/diseo/data");
}

#[test]
fn mount_vfat_uses_options_not_chown_and_skips_swap() {
    let f = MFake {
        log: RefCell::new(vec![]),
        fail: vec![],
        auto: None,
    };
    let plan = gpt(vec![
        p(Fs::Fat32, Some(100), Some("USB")),
        p(Fs::Swap, None, None),
    ]);
    let r = run_after(&f, &plan, &AfterFormat::Mount(who()));
    let log = f.log.borrow();
    assert!(log
        .iter()
        .any(|l| l.contains("-t vfat") && l.contains("uid=1000,gid=1000,umask=022")));
    assert!(!log.iter().any(|l| l.starts_with("chown")));
    assert_eq!(
        log.iter().filter(|l| l.starts_with("mount ")).count(),
        1,
        "swap is never mounted"
    );
    assert_eq!(r.mounted.len(), 1);
}

#[test]
fn ntfs_falls_back_to_ntfs3g_and_cleans_up_when_nothing_works() {
    let f = MFake {
        log: RefCell::new(vec![]),
        fail: vec![("mount", "ntfs3")],
        auto: None,
    };
    let r = run_after(
        &f,
        &gpt(vec![p(Fs::Ntfs, None, Some("disk"))]),
        &AfterFormat::Mount(who()),
    );
    assert!(f.log.borrow().iter().any(|l| l.contains("-t ntfs-3g")));
    assert_eq!(r.mounted.len(), 1);

    let f = MFake {
        log: RefCell::new(vec![]),
        fail: vec![("mount", "-t")],
        auto: None,
    };
    let (d, a) = fmt_auth(true);
    let e = apply_then(
        &f,
        &a,
        &d,
        &gpt(vec![p(Fs::Ext4, None, Some("data"))]),
        TargetOs::Linux,
        false,
        &mut || Ok(()),
        &AfterFormat::Mount(who()),
    )
    .unwrap_err();
    assert!(e.to_string().contains("mount"), "{e}");
    assert!(
        f.log
            .borrow()
            .iter()
            .any(|l| l == "rmdir /run/media/diseo/data"),
        "empty mount point removed"
    );
}

#[test]
fn a_hostile_user_name_cannot_steer_the_mount_path() {
    let f = MFake {
        log: RefCell::new(vec![]),
        fail: vec![],
        auto: None,
    };
    let evil = MountAs {
        uid: 1234,
        gid: 1234,
        user: "../../etc".into(),
    };
    let r = run_after(
        &f,
        &gpt(vec![p(Fs::Ext4, None, Some("data"))]),
        &AfterFormat::Mount(evil),
    );
    assert_eq!(r.mounted[0].mountpoint, "/run/media/1234/data");
}

#[test]
fn an_auto_mounted_volume_is_reused_and_keep_unmounted_puts_it_back() {
    let f = MFake {
        log: RefCell::new(vec![]),
        fail: vec![],
        auto: Some("/run/media/diseo/data\n"),
    };
    let plan = gpt(vec![p(Fs::Ext4, None, Some("data"))]);
    let r = run_after(&f, &plan, &AfterFormat::Mount(who()));
    assert_eq!(r.mounted[0].mountpoint, "/run/media/diseo/data");
    assert!(
        !f.log.borrow().iter().any(|l| l.starts_with("mount ")),
        "no second mount"
    );

    let f = MFake {
        log: RefCell::new(vec![]),
        fail: vec![],
        auto: Some("/run/media/diseo/data\n"),
    };
    let r = run_after(&f, &plan, &AfterFormat::KeepUnmounted);
    assert!(f
        .log
        .borrow()
        .iter()
        .any(|l| l == "umount /run/media/diseo/data"));
    assert!(r.mounted.is_empty());
}

#[test]
fn leave_keeps_the_old_behaviour_and_dry_run_lists_the_plan() {
    let f = MFake {
        log: RefCell::new(vec![]),
        fail: vec![],
        auto: None,
    };
    run_after(
        &f,
        &gpt(vec![p(Fs::Ext4, None, Some("data"))]),
        &AfterFormat::Leave,
    );
    assert!(!f
        .log
        .borrow()
        .iter()
        .any(|l| l.starts_with("mount ") || l.starts_with("umount") || l.starts_with("findmnt")));
    let (d, a) = fmt_auth(false);
    let r = apply_then(
        &MFake {
            log: RefCell::new(vec![]),
            fail: vec![],
            auto: None,
        },
        &a,
        &d,
        &gpt(vec![p(Fs::Ext4, None, Some("data"))]),
        TargetOs::Linux,
        false,
        &mut || panic!(),
        &AfterFormat::Mount(who()),
    )
    .unwrap();
    assert!(
        r.dry_run
            && r.commands.iter().any(|c| c.starts_with("mount -t ext4"))
            && r.mounted.is_empty()
    );
}

#[test]
fn windows_script_assigns_letters_only_when_asked() {
    let plan = gpt(vec![p(Fs::Ntfs, None, Some("data"))]);
    let parts = plan.resolve(GIB, TargetOs::Windows).unwrap();
    let with = voidforge_core::format::windows::script_with(1, &plan, &parts, true);
    let without = voidforge_core::format::windows::script_with(1, &plan, &parts, false);
    assert!(with.contains("-AssignDriveLetter") && !without.contains("-AssignDriveLetter"));
    assert_eq!(
        voidforge_core::format::windows::script(1, &plan, &parts),
        with
    );
    let json = r#"[{"Index":1,"Offset":1048576,"Size":1,"Type":"Basic","FileSystem":"NTFS","Label":"data","DriveLetter":"E"}]"#;
    let m = voidforge_core::format::windows_letters(&parts, json);
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].mountpoint, "E:\\");
    assert!(
        voidforge_core::format::windows_letters(&parts, &json.replace("\"E\"", "\"\"")).is_empty()
    );
}
