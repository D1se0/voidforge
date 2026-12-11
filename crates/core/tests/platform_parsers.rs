use voidforge_core::device::*;
use voidforge_core::platform::linux::parse_lsblk;
use voidforge_core::platform::windows::parse_windows;
use voidforge_core::watch::*;

const LSBLK: &str = include_str!("fixtures/lsblk_host.json");
const WIN: &str = include_str!("fixtures/windows_enum.json");

#[test]
fn linux_real_fixture() {
    let d = parse_lsblk(LSBLK).unwrap();
    let sda = d.iter().find(|x| x.path == "/dev/sda").unwrap();
    let sdb = d.iter().find(|x| x.path == "/dev/sdb").unwrap();
    assert!(sda.is_protected(), "{:?}", sda.protection_reasons());
    assert!(sda
        .partitions
        .iter()
        .any(|p| p.mountpoints.contains(&"/".to_string())));
    assert!(!sdb.is_protected());
    assert_eq!(sdb.size_bytes, 20 * 1024 * 1024 * 1024);
    assert_eq!(sda.bus, Bus::Virtual);
    assert!(
        d.iter().all(|x| !x.path.contains("sr")),
        "optical drives skipped"
    );
    let ids: std::collections::HashSet<_> = d.iter().map(|x| &x.id).collect();
    assert_eq!(ids.len(), d.len(), "ids unique");
}

fn lsblk(children_json: &str, top: &str) -> String {
    format!(
        r#"{{"blockdevices":[{{"name":"vda","path":"/dev/vda","type":"disk","size":1000,"model":"X","tran":"nvme","rota":false,"rm":false,"mountpoints":[{top}],"children":[{children_json}]}}]}}"#
    )
}

#[test]
fn linux_lvm_on_partition_marks_system() {
    let j = lsblk(
        r#"{"name":"vda1","type":"part","size":500,"mountpoints":[null],"children":[{"name":"vg-root","type":"lvm","size":400,"mountpoints":["/"]}]}"#,
        "null",
    );
    let d = parse_lsblk(&j).unwrap();
    assert_eq!(d[0].bus, Bus::Nvme);
    assert!(d[0].is_protected());
}

#[test]
fn linux_swap_efi_and_whole_disk_fs() {
    let j = lsblk(
        r#"{"name":"vda1","type":"part","size":1,"parttype":"c12a7328-f81f-11d2-ba4b-00a0c93ec93b","mountpoints":[]},{"name":"vda2","type":"part","size":1,"fstype":"swap","mountpoints":["[SWAP]"]}"#,
        "null",
    );
    let d = &parse_lsblk(&j).unwrap()[0];
    assert!(d.partitions[0].is_efi && d.partitions[1].is_swap && d.is_protected());
    let j = r#"{"blockdevices":[{"name":"sdc","type":"disk","size":5,"fstype":"ext4","mountpoints":["/mnt/x"]}]}"#;
    let d = &parse_lsblk(j).unwrap()[0];
    assert_eq!(d.path, "/dev/sdc");
    assert!(d.is_protected());
}

#[test]
fn linux_loop_and_garbage() {
    let j = r#"{"blockdevices":[{"name":"loop3","type":"loop","size":10,"mountpoints":[]}]}"#;
    let d = &parse_lsblk(j).unwrap()[0];
    assert_eq!((d.id.as_str(), d.bus), ("LOOP-3", Bus::Loop));
    assert!(parse_lsblk("not json").is_err());
}

#[test]
fn windows_real_fixture() {
    let d = parse_windows(WIN).unwrap();
    assert_eq!(d.len(), 2);
    assert_eq!(d[0].path, r"\\.\PHYSICALDRIVE0");
    assert!(d[0].is_protected());
    assert!(d[0]
        .protection_reasons()
        .iter()
        .any(|r| matches!(r, ProtectionReason::SystemMount(m) if m == r"C:\")));
    assert_eq!(d[1].id, "DISK-1");
    assert!(!d[1].os_system_flag);
    assert_eq!(
        d[1].serial.as_deref(),
        Some("01EC_7FD6_36C3_001B_000C_2969_103B_A314")
    );
    assert_eq!(d[1].bus, Bus::Nvme);
    assert_eq!(d[1].rotational, Some(false));
    // E: is mounted -> reported as in use (must be dismounted before any destructive op)
    assert_eq!(
        d[1].protection_reasons(),
        vec![ProtectionReason::InUse(r"E:\".into())]
    );
}

#[test]
fn windows_shapes() {
    assert!(parse_windows("").unwrap().is_empty());
    let one = r#"{"Number":2,"Size":5,"BusType":"USB","IsBoot":false,"IsSystem":false,"Partitions":null}"#;
    let d = &parse_windows(one).unwrap()[0];
    assert!(d.removable && d.partitions.is_empty() && !d.is_protected());
    let single = r#"[{"Number":3,"Partitions":{"Index":1,"Size":4,"Type":"Basic"}}]"#;
    assert_eq!(parse_windows(single).unwrap()[0].partitions.len(), 1);
    assert!(parse_windows("{oops").is_err());
}

#[test]
fn hotplug_diff() {
    let mut a = voidforge_core::mock::test_disk();
    let b = voidforge_core::mock::system_disk();
    assert_eq!(diff(&[], &[a.clone()]).len(), 1);
    assert!(matches!(
        diff(&[a.clone(), b.clone()], std::slice::from_ref(&b))[0],
        DeviceEvent::Removed { .. }
    ));
    let old = a.clone();
    a.partitions.push(PartitionInfo {
        index: 1,
        ..Default::default()
    });
    assert!(matches!(diff(&[old], &[a])[0], DeviceEvent::Changed { .. }));
    assert!(diff(std::slice::from_ref(&b), std::slice::from_ref(&b)).is_empty());
}

#[test]
fn watcher_polls() {
    use std::cell::RefCell;
    struct P(RefCell<Vec<DeviceInfo>>);
    impl DeviceProvider for P {
        fn list(&self) -> Result<Vec<DeviceInfo>, DeviceError> {
            Ok(self.0.borrow().clone())
        }
    }
    let p = P(RefCell::new(vec![]));
    let mut w = Watcher::new(&p).unwrap();
    assert!(w.poll().unwrap().is_empty());
    p.0.borrow_mut().push(voidforge_core::mock::test_disk());
    assert!(matches!(w.poll().unwrap()[0], DeviceEvent::Added { .. }));
    assert!(w.poll().unwrap().is_empty());
    assert!(DeviceProvider::get(&p, "disk-1").is_ok());
    assert!(DeviceProvider::get(&p, "nope").is_err());
}
