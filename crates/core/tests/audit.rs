use voidforge_core::audit::*;

fn entry(r: &'static str) -> NewEntry<'static> {
    NewEntry {
        device_id: "DISK-1",
        device_path: "/dev/sdb",
        operation: "wipe",
        method: "zero",
        mode: "dry-run",
        result: r,
        details: serde_json::json!({}),
    }
}

#[test]
fn chain_is_valid_and_survives_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a.jsonl");
    let mut l = AuditLog::open(&p).unwrap();
    l.append(entry("ok")).unwrap();
    l.append(entry("ok")).unwrap();
    drop(l);
    let mut l = AuditLog::open(&p).unwrap();
    l.append(entry("fail")).unwrap();
    assert_eq!(AuditLog::verify(&p).unwrap(), 3);
}

#[test]
fn tampering_is_detected() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a.jsonl");
    let mut l = AuditLog::open(&p).unwrap();
    l.append(entry("ok")).unwrap();
    l.append(entry("ok")).unwrap();
    let s = std::fs::read_to_string(&p)
        .unwrap()
        .replacen("\"ok\"", "\"hacked\"", 1);
    std::fs::write(&p, s).unwrap();
    assert!(matches!(
        AuditLog::verify(&p),
        Err(AuditError::ChainBroken(1))
    ));
    assert!(AuditLog::open(&p).is_err());
}

#[test]
fn deleted_line_is_detected() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a.jsonl");
    let mut l = AuditLog::open(&p).unwrap();
    for _ in 0..3 {
        l.append(entry("ok")).unwrap();
    }
    let s = std::fs::read_to_string(&p).unwrap();
    let kept: Vec<&str> = s
        .lines()
        .enumerate()
        .filter(|(i, _)| *i != 1)
        .map(|(_, l)| l)
        .collect();
    std::fs::write(&p, kept.join("\n") + "\n").unwrap();
    assert!(AuditLog::verify(&p).is_err());
}
