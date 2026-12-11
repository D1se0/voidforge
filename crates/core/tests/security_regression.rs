//! Battery that tries every way to bypass the protections. System disk must ALWAYS fail.
use voidforge_core::device::*;
use voidforge_core::mock::*;
use voidforge_core::safety::*;

fn guard(allow: bool, test: Option<&str>, override_system: bool) -> Guard {
    let mut c = SafetyConfig::from_values(if allow { Some("1") } else { None }, test);
    c.override_system = override_system;
    Guard::new(c)
}
fn ack(id: &str) -> Confirmation {
    Confirmation {
        acknowledged: true,
        typed_id: id.into(),
    }
}
const DESTRUCTIVE: [Operation; 4] = [
    Operation::Wipe,
    Operation::Format,
    Operation::Partition,
    Operation::Shred,
];
const CALLERS: [Caller; 3] = [Caller::Cli, Caller::Gui, Caller::Helper];

#[test]
fn system_disk_always_blocked_without_override() {
    for dev in [system_disk(), windows_system_disk()] {
        for allow in [false, true] {
            for test in [None, Some(dev.id.as_str()), Some(dev.path.as_str())] {
                for op in DESTRUCTIVE {
                    for caller in CALLERS {
                        let r =
                            guard(allow, test, false).authorize(&dev, op, caller, &ack(&dev.id));
                        assert!(
                            matches!(r, Err(SafetyError::Protected { .. })),
                            "{dev:?} {op:?} {caller:?} -> {r:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn gui_can_never_override_system_disk() {
    let dev = system_disk();
    for op in DESTRUCTIVE {
        let r = guard(true, None, true).authorize(&dev, op, Caller::Gui, &ack(&dev.id));
        assert!(matches!(r, Err(SafetyError::Protected { .. })));
    }
}

#[test]
fn helper_can_never_override_system_disk() {
    let dev = system_disk();
    for op in DESTRUCTIVE {
        let r = guard(true, None, true).authorize(&dev, op, Caller::Helper, &ack(&dev.id));
        assert!(matches!(r, Err(SafetyError::Protected { .. })));
    }
}

#[test]
fn engine_override_works_for_cli_only() {
    let dev = system_disk();
    let r = guard(true, None, true).authorize(&dev, Operation::Wipe, Caller::Cli, &ack(&dev.id));
    assert_eq!(r.unwrap().mode, Mode::Real);
}

#[test]
fn every_protection_reason_blocks() {
    let mut cases: Vec<DeviceInfo> = vec![];
    let base = test_disk();
    let part = |f: fn(&mut PartitionInfo)| {
        let mut p = PartitionInfo {
            index: 1,
            ..Default::default()
        };
        f(&mut p);
        let mut d = base.clone();
        d.partitions = vec![p];
        d
    };
    cases.push(part(|p| p.is_efi = true));
    cases.push(part(|p| p.is_boot = true));
    cases.push(part(|p| p.is_swap = true));
    cases.push(part(|p| p.mountpoints = vec!["/".into()]));
    cases.push(part(|p| p.mountpoints = vec!["/boot".into()]));
    cases.push(part(|p| p.mountpoints = vec!["c:\\".into()]));
    cases.push(part(|p| p.mountpoints = vec!["/mnt/data".into()])); // merely in use
    let mut flagged = base.clone();
    flagged.os_system_flag = true;
    cases.push(flagged);
    for d in cases {
        let r = guard(true, None, false).authorize(&d, Operation::Wipe, Caller::Cli, &ack(&d.id));
        assert!(matches!(r, Err(SafetyError::Protected { .. })), "{d:?}");
    }
}

#[test]
fn dry_run_is_default_and_never_real() {
    let d = test_disk();
    let a = guard(false, None, false)
        .authorize(&d, Operation::Wipe, Caller::Gui, &Confirmation::default())
        .unwrap();
    assert_eq!(a.mode, Mode::DryRun);
}

#[test]
fn only_exact_1_enables_destructive() {
    for v in ["0", "true", "yes", "", " 2", "11"] {
        assert!(
            !SafetyConfig::from_values(Some(v), None).allow_destructive,
            "{v}"
        );
    }
    assert!(SafetyConfig::from_values(Some(" 1 "), None).allow_destructive);
}

#[test]
fn whitelist_enforced_in_test_mode() {
    let d = test_disk();
    for list in ["", "DISK-9", "/dev/sdz", "DISK-10"] {
        let r =
            guard(true, Some(list), false).authorize(&d, Operation::Wipe, Caller::Cli, &ack(&d.id));
        assert_eq!(r, Err(SafetyError::NotWhitelisted(d.id.clone())));
    }
    for list in ["DISK-1", "disk-1", "DISK-9, DISK-1", "/dev/sdb"] {
        assert!(
            guard(true, Some(list), false)
                .authorize(&d, Operation::Wipe, Caller::Cli, &ack(&d.id))
                .is_ok(),
            "{list}"
        );
    }
}

#[test]
fn confirmation_rules() {
    let d = test_disk();
    let g = guard(true, None, false);
    let no = Confirmation::default();
    assert_eq!(
        g.authorize(&d, Operation::Wipe, Caller::Gui, &no),
        Err(SafetyError::ConfirmationRequired)
    );
    let unchecked = Confirmation {
        acknowledged: false,
        typed_id: "DISK-1".into(),
    };
    assert_eq!(
        g.authorize(&d, Operation::Wipe, Caller::Gui, &unchecked),
        Err(SafetyError::ConfirmationRequired)
    );
    let empty = Confirmation {
        acknowledged: true,
        typed_id: "  ".into(),
    };
    assert_eq!(
        g.authorize(&d, Operation::Wipe, Caller::Helper, &empty),
        Err(SafetyError::ConfirmationRequired)
    );
    assert_eq!(
        g.authorize(&d, Operation::Wipe, Caller::Gui, &ack("DISK-2")),
        Err(SafetyError::ConfirmationMismatch)
    );
    assert!(g
        .authorize(&d, Operation::Wipe, Caller::Gui, &ack("disk-1"))
        .is_ok());
    assert!(g
        .authorize(&d, Operation::Wipe, Caller::Gui, &ack("wxyz"))
        .is_ok()); // serial tail
                   // --yes only helps the CLI
    let mut c = SafetyConfig::from_values(Some("1"), None);
    c.cli_assume_yes = true;
    let g = Guard::new(c);
    assert!(g.authorize(&d, Operation::Wipe, Caller::Cli, &no).is_ok());
    assert!(g.authorize(&d, Operation::Wipe, Caller::Gui, &no).is_err());
}

#[test]
fn read_only_ops_allowed_on_system_disk_but_never_real() {
    let d = system_disk();
    let a = guard(true, None, false)
        .authorize(
            &d,
            Operation::ReadOnly,
            Caller::Gui,
            &Confirmation::default(),
        )
        .unwrap();
    assert_eq!(a.mode, Mode::ReadOnly);
}

#[test]
fn malicious_paths_rejected() {
    for p in [
        "",
        "/dev/sda; rm -rf /",
        "/dev/../etc/passwd",
        "/dev/sda\n",
        "/dev/",
        "/dev/sd",
        "/dev/sda1/../..",
        "/etc/passwd",
        "relative.img",
        "/tmp/x.txt",
        "/dev/null",
        "/dev/zero",
        "/dev/mem",
        "/dev/nvme0",
        "/dev/loopX",
        r"\\.\PHYSICALDRIVE",
        r"\\.\PHYSICALDRIVE1x",
        r"C:\Windows\..\x.img",
        "/tmp/../etc/shadow.img",
        "/dev/sda\0",
    ] {
        assert!(validate_device_path(p).is_err(), "should reject {p:?}");
    }
    for p in [
        "/dev/sdb",
        "/dev/nvme0n1",
        "/dev/loop7",
        "/dev/vdb",
        r"\\.\PHYSICALDRIVE1",
        "/tmp/disk.img",
        r"D:\vm\t.vhdx",
        "/dev/mmcblk0",
    ] {
        assert!(validate_device_path(p).is_ok(), "should accept {p:?}");
    }
}

#[test]
fn malicious_path_in_device_rejected_by_guard() {
    let mut d = test_disk();
    d.path = "/dev/sdb; reboot".into();
    assert!(matches!(
        guard(false, None, false).authorize(
            &d,
            Operation::ReadOnly,
            Caller::Cli,
            &Confirmation::default()
        ),
        Err(SafetyError::InvalidPath(_))
    ));
}

mod props {
    use super::*;
    use proptest::prelude::*;
    proptest! {
        #[test]
        fn arbitrary_paths_never_panic_and_traversal_never_accepted(s in ".{0,300}") {
            let r = validate_device_path(&s);
            if s.split(['/', '\\']).any(|x| x == "..") || s.chars().any(|c| c.is_control()) {
                prop_assert!(r.is_err());
            }
        }
        #[test]
        fn protected_device_never_authorized_destructively(
            allow in any::<bool>(), caller in 0usize..3, op in 0usize..4, typed in "[A-Za-z0-9-]{0,12}", ack_ in any::<bool>()
        ) {
            let d = system_disk();
            let c = Confirmation { acknowledged: ack_, typed_id: typed };
            let r = guard(allow, None, false).authorize(&d, DESTRUCTIVE[op], CALLERS[caller], &c);
            prop_assert!(r.is_err());
        }
    }
}
