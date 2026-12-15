#![cfg(unix)]
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use voidforge_core::audit::AuditLog;
use voidforge_core::device::{Bus, DeviceError, DeviceInfo};
use voidforge_core::format::TargetOs;
use voidforge_core::mock::{system_disk, test_disk, MockProvider};
use voidforge_core::platform::CommandRunner;
use voidforge_core::safety::SafetyConfig;
use voidforge_helper::{HelperConfig, Services, Shared};

const TOKEN: &str = "0123456789abcdef0123456789abcdef-test-token";

struct NoRunner;
impl CommandRunner for NoRunner {
    fn run(&self, _p: &str, _a: &[&str], _s: Option<&str>) -> Result<String, DeviceError> {
        Ok(String::new())
    }
}

struct H {
    sh: Arc<Shared>,
    r: BufReader<UnixStream>,
    w: UnixStream,
    id: u64,
    events: Vec<Value>,
    tmp: tempfile::TempDir,
    devs: Arc<Mutex<Vec<DeviceInfo>>>,
}

fn file_disk(path: &Path, size: u64) -> DeviceInfo {
    DeviceInfo {
        id: "DISK-9".into(),
        path: path.to_string_lossy().into_owned(),
        model: "File disk".into(),
        serial: Some("FILE0009ABCD".into()),
        size_bytes: size,
        bus: Bus::Virtual,
        rotational: Some(false),
        removable: false,
        partitions: vec![],
        os_system_flag: false,
    }
}

fn harness(allow: bool, whitelist: Option<&str>, delay_ms: u64, rate: u32) -> H {
    let tmp = tempfile::tempdir().unwrap();
    let mut devs = vec![system_disk(), test_disk()];
    let img = tmp.path().join("out/disk9.img");
    std::fs::create_dir_all(tmp.path().join("out")).unwrap();
    std::fs::write(&img, vec![0xABu8; 4 << 20]).unwrap();
    devs.push(file_disk(&img, 4 << 20));
    let devs = Arc::new(Mutex::new(devs));
    let d2 = devs.clone();
    let svc = Services {
        provider: Arc::new(move || Box::new(MockProvider(d2.lock().unwrap().clone()))),
        runner: Arc::new(NoRunner),
        os: TargetOs::Linux,
    };
    let mut safety = SafetyConfig::from_values(if allow { Some("1") } else { None }, whitelist);
    // even if the environment tried: the helper must ignore these
    safety.override_system = true;
    safety.cli_assume_yes = true;
    let mut cfg = HelperConfig::new(
        safety,
        tmp.path().join("audit.jsonl"),
        TOKEN.into(),
        tmp.path().join("ckpt"),
    );
    cfg.output_roots = vec![tmp.path().join("out")];
    cfg.min_confirm_delay = Duration::from_millis(delay_ms);
    cfg.direct_io = false;
    cfg.rate_per_sec = rate;
    let sh = Shared::new(cfg, svc).unwrap();
    let (c, s) = UnixStream::pair().unwrap();
    let s2 = s.try_clone().unwrap();
    let sh2 = sh.clone();
    std::thread::spawn(move || sh2.serve(BufReader::new(s), s2));
    c.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    H {
        sh,
        r: BufReader::new(c.try_clone().unwrap()),
        w: c,
        id: 0,
        events: vec![],
        tmp,
        devs,
    }
}

impl H {
    fn raw(&mut self, line: &str) {
        let _ = writeln!(self.w, "{line}"); // the server may already have closed the connection
    }
    fn read(&mut self) -> Option<Value> {
        let mut l = String::new();
        match self.r.read_line(&mut l) {
            Ok(0) | Err(_) => None,
            Ok(_) => serde_json::from_str(&l).ok(),
        }
    }
    /// Sends a request and returns its reply (events seen meanwhile are kept in `events`).
    fn call(&mut self, mut v: Value) -> Value {
        self.id += 1;
        v["id"] = self.id.into();
        self.raw(&v.to_string());
        loop {
            let r = self.read().expect("connection closed");
            if r.get("event").is_some() {
                self.events.push(r);
            } else if r["id"] == self.id {
                return r;
            }
        }
    }
    fn hello(&mut self) -> Value {
        self.call(json!({ "op": "hello", "token": TOKEN, "client": "test", "version": 1 }))
    }
    fn wait_job(&mut self, job: u64) -> Value {
        loop {
            if let Some(i) = self
                .events
                .iter()
                .position(|e| e["event"] == "job_done" && e["job"] == job)
            {
                return self.events.remove(i);
            }
            let r = self.read().expect("connection closed while waiting");
            self.events.push(r);
        }
    }
    fn code(r: &Value) -> String {
        assert_eq!(r["ok"], false, "{r}");
        r["error"]["code"].as_str().unwrap().to_string()
    }
    fn prepare_wipe(&mut self, dev: &str) -> Value {
        self.call(json!({ "op": "prepare", "action": { "kind": "wipe", "device_id": dev, "method": "zero", "verify": "last" } }))
    }
    fn out(&self, rel: &str) -> String {
        self.tmp
            .path()
            .join("out")
            .join(rel)
            .to_string_lossy()
            .into_owned()
    }
}

#[test]
fn nothing_works_before_hello() {
    let mut h = harness(true, None, 0, 100);
    for op in [
        json!({"op":"ping"}),
        json!({"op":"list_devices"}),
        json!({"op":"jobs"}),
    ] {
        assert_eq!(H::code(&h.call(op)), "unauthenticated");
    }
    let r = h.prepare_wipe("DISK-1");
    assert_eq!(H::code(&r), "unauthenticated");
}

#[test]
fn wrong_token_is_refused_and_connection_dropped_after_three() {
    let mut h = harness(true, None, 0, 100);
    for _ in 0..3 {
        let r =
            h.call(json!({ "op": "hello", "token": "x".repeat(44), "client": "t", "version": 1 }));
        assert_eq!(H::code(&r), "auth_failed");
    }
    h.id += 1;
    h.raw(&json!({"id": 99, "op": "ping"}).to_string());
    assert!(h.read().is_none(), "connection must be closed");
}

#[test]
fn list_marks_protected_devices() {
    let mut h = harness(true, None, 0, 100);
    assert_eq!(h.hello()["ok"], true);
    let r = h.call(json!({"op":"list_devices"}));
    let d = r["result"]["devices"].as_array().unwrap();
    assert_eq!(
        d.iter().find(|x| x["id"] == "DISK-0").unwrap()["protected"],
        true
    );
    assert_eq!(
        d.iter().find(|x| x["id"] == "DISK-1").unwrap()["protected"],
        false
    );
}

#[test]
fn unknown_fields_and_override_attempts_are_rejected() {
    let mut h = harness(true, None, 0, 100);
    h.hello();
    for bad in [
        json!({"op":"prepare","override_system":true,"action":{"kind":"wipe","device_id":"DISK-0","method":"zero","verify":"none"}}),
        json!({"op":"prepare","action":{"kind":"wipe","device_id":"DISK-0","method":"zero","verify":"none","override_system":true}}),
        json!({"op":"prepare","action":{"kind":"wipe","device_id":"DISK-0","method":"zero","verify":"none","i_know_what_i_am_doing":true}}),
        json!({"op":"execute","confirm_id":"0".repeat(32),"acknowledged":true,"typed":"DISK-0","skip_countdown":true}),
        json!({"op":"nuke_everything"}),
        json!({"op":"prepare","action":{"kind":"wipe","device_id":"/dev/sda","method":"zero","verify":"none"}}),
        json!({"op":"prepare","action":{"kind":"wipe","device_id":"DISK-1; rm -rf /","method":"zero","verify":"none"}}),
        json!({"op":"prepare","action":{"kind":"wipe","device_id":"disk-1","method":"zero","verify":"none"}}),
    ] {
        let r = h.call(bad.clone());
        assert_eq!(r["ok"], false, "{bad} -> {r}");
        assert!(
            matches!(H::code(&r).as_str(), "bad_request" | "invalid_parameter"),
            "{bad} -> {r}"
        );
    }
}

#[test]
fn system_disk_can_never_be_prepared_even_in_real_mode() {
    let mut h = harness(true, None, 0, 100);
    h.hello();
    let r = h.prepare_wipe("DISK-0");
    assert_eq!(H::code(&r), "forbidden");
    assert!(
        r["error"]["message"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("protected"),
        "{r}"
    );
    let r = h.call(json!({"op":"prepare","action":{"kind":"format","device_id":"DISK-0","template":"usb-universal"}}));
    assert_eq!(H::code(&r), "forbidden");
    // --release does not help for a system disk with a critical mount
    let r = h.call(json!({"op":"prepare","action":{"kind":"wipe","device_id":"DISK-0","method":"zero","verify":"none","release":true}}));
    assert_eq!(H::code(&r), "forbidden");
}

#[test]
fn whitelist_is_enforced() {
    let mut h = harness(true, Some("DISK-9"), 0, 100);
    h.hello();
    assert_eq!(H::code(&h.prepare_wipe("DISK-1")), "forbidden");
    assert_eq!(h.prepare_wipe("DISK-9")["ok"], true);
}

#[test]
fn confirmation_flow_is_two_step_single_use_and_timed() {
    let mut h = harness(true, Some("DISK-9"), 700, 100);
    h.hello();
    // execute with an id that was never prepared
    let r = h.call(
        json!({"op":"execute","confirm_id":"a".repeat(32),"acknowledged":true,"typed":"DISK-9"}),
    );
    assert_eq!(H::code(&r), "not_found");
    let p = h.prepare_wipe("DISK-9");
    assert_eq!(p["ok"], true, "{p}");
    let cid = p["result"]["confirm_id"].as_str().unwrap().to_string();
    assert_eq!(p["result"]["mode"], "real");
    // too early: the server enforces the countdown, and keeps the token
    let r = h.call(json!({"op":"execute","confirm_id":cid,"acknowledged":true,"typed":"DISK-9"}));
    assert_eq!(H::code(&r), "too_early");
    std::thread::sleep(Duration::from_millis(800));
    // a wrong phrase is refused AND burns the token
    let r = h.call(json!({"op":"execute","confirm_id":cid,"acknowledged":true,"typed":"DISK-1"}));
    assert_eq!(H::code(&r), "forbidden");
    let r = h.call(json!({"op":"execute","confirm_id":cid,"acknowledged":true,"typed":"DISK-9"}));
    assert_eq!(H::code(&r), "not_found");
    // un-ticked checkbox
    let cid = h.prepare_wipe("DISK-9")["result"]["confirm_id"]
        .as_str()
        .unwrap()
        .to_string();
    std::thread::sleep(Duration::from_millis(800));
    let r = h.call(json!({"op":"execute","confirm_id":cid,"acknowledged":false,"typed":"DISK-9"}));
    assert_eq!(H::code(&r), "forbidden");
    // nothing was written by any refused attempt
    assert!(std::fs::read(h.out("disk9.img"))
        .unwrap()
        .iter()
        .all(|&b| b == 0xAB));
}

#[test]
fn real_wipe_of_a_file_disk_end_to_end() {
    let mut h = harness(true, Some("DISK-9"), 0, 100);
    h.hello();
    let p = h.call(json!({"op":"prepare","action":{"kind":"wipe","device_id":"DISK-9","method":"zero","verify":"last","cert_dir": h.out("certs")}}));
    assert_eq!(p["ok"], true, "{p}");
    let cid = p["result"]["confirm_id"].as_str().unwrap().to_string();
    // the serial tail is an accepted confirmation too (lower case)
    let e = h.call(json!({"op":"execute","confirm_id":cid,"acknowledged":true,"typed":"abcd"}));
    assert_eq!(e["ok"], true, "{e}");
    let job = e["result"]["job_id"].as_u64().unwrap();
    let done = h.wait_job(job);
    assert_eq!(done["status"], "completed", "{done}");
    assert!(
        std::fs::read(h.out("disk9.img"))
            .unwrap()
            .iter()
            .all(|&b| b == 0),
        "file disk must be zeroed"
    );
    assert!(h.events.iter().any(|e| e["event"] == "progress"));
    let cert = done["result"]["certificate"].as_str().unwrap();
    assert!(Path::new(cert).exists() && Path::new(cert).with_extension("pdf").exists());
    // audit chain intact and complete
    let n = AuditLog::verify(&h.tmp.path().join("audit.jsonl")).unwrap();
    assert!(n >= 4, "audit entries: {n}");
    let text = std::fs::read_to_string(h.tmp.path().join("audit.jsonl")).unwrap();
    for needle in ["\"prepare\"", "\"started\"", "\"Completed\""] {
        assert!(text.contains(needle), "audit missing {needle}");
    }
    // the device is free again
    assert_eq!(h.prepare_wipe("DISK-9")["ok"], true);
}

#[test]
fn dry_run_helper_never_writes() {
    let mut h = harness(false, Some("DISK-9"), 0, 100);
    assert_eq!(h.hello()["result"]["mode"], "dry-run");
    let p = h.prepare_wipe("DISK-9");
    assert_eq!(p["result"]["mode"], "dry-run");
    let e = h.call(json!({"op":"execute","confirm_id":p["result"]["confirm_id"],"acknowledged":true,"typed":"DISK-9"}));
    let done = h.wait_job(e["result"]["job_id"].as_u64().unwrap());
    assert_eq!(done["status"], "completed");
    assert!(
        std::fs::read(h.out("disk9.img"))
            .unwrap()
            .iter()
            .all(|&b| b == 0xAB),
        "dry-run must not write"
    );
}

#[test]
fn device_changed_between_prepare_and_execute_is_detected() {
    let mut h = harness(true, Some("DISK-9"), 0, 100);
    h.hello();
    let cid = h.prepare_wipe("DISK-9")["result"]["confirm_id"]
        .as_str()
        .unwrap()
        .to_string();
    // someone swaps the disk behind the same id
    h.devs
        .lock()
        .unwrap()
        .iter_mut()
        .find(|d| d.id == "DISK-9")
        .unwrap()
        .serial = Some("OTHER000SERIAL".into());
    let r = h.call(json!({"op":"execute","confirm_id":cid,"acknowledged":true,"typed":"DISK-9"}));
    assert_eq!(H::code(&r), "device_changed");
    assert!(std::fs::read(h.out("disk9.img"))
        .unwrap()
        .iter()
        .all(|&b| b == 0xAB));
}

#[test]
fn device_that_becomes_protected_is_refused_at_execute() {
    let mut h = harness(true, Some("DISK-9"), 0, 100);
    h.hello();
    let cid = h.prepare_wipe("DISK-9")["result"]["confirm_id"]
        .as_str()
        .unwrap()
        .to_string();
    {
        let mut d = h.devs.lock().unwrap();
        let x = d.iter_mut().find(|d| d.id == "DISK-9").unwrap();
        x.partitions = system_disk().partitions; // now mounted as / and EFI
    }
    let r = h.call(json!({"op":"execute","confirm_id":cid,"acknowledged":true,"typed":"DISK-9"}));
    assert!(
        ["forbidden", "device_changed"].contains(&H::code(&r).as_str()),
        "{r}"
    );
    assert!(std::fs::read(h.out("disk9.img"))
        .unwrap()
        .iter()
        .all(|&b| b == 0xAB));
}

#[test]
fn format_plans_are_validated_at_prepare() {
    let mut h = harness(false, Some("DISK-1"), 0, 100);
    h.hello();
    let ok = h.call(json!({"op":"prepare","action":{"kind":"format","device_id":"DISK-1","table":"gpt","parts":["ext4:rest:DATA"]}}));
    assert_eq!(ok["ok"], true, "{ok}");
    for parts in [
        json!(["ext4:rest:A;rm -rf /"]),
        json!(["ext4:99999:BIG"]),
        json!(["nosuchfs:rest:X"]),
        json!([]),
    ] {
        let r = h.call(json!({"op":"prepare","action":{"kind":"format","device_id":"DISK-1","table":"gpt","parts":parts}}));
        assert_eq!(H::code(&r), "invalid_parameter", "{parts} -> {r}");
    }
    let r = h.call(json!({"op":"prepare","action":{"kind":"format","device_id":"DISK-1","template":"usb-universal","table":"gpt"}}));
    assert_eq!(H::code(&r), "invalid_parameter");
}

#[test]
fn output_paths_are_confined() {
    let mut h = harness(false, None, 0, 100);
    h.hello();
    let img = h.out("src.img");
    std::fs::write(&img, vec![0u8; 1 << 20]).unwrap();
    let src = json!({"kind":"image","path":img});
    for (dest, want) in [
        ("/etc/voidforge-evil", "forbidden"),
        ("/tmp/x", "forbidden"),
        ("relative/dir", "invalid_parameter"),
        ("/etc/../etc/x", "invalid_parameter"),
    ] {
        let r = h.call(json!({"op":"recover_scan","source":src,"session":dest}));
        assert_eq!(H::code(&r), want, "{dest} -> {r}");
        let r = h.call(
            json!({"op":"recover_extract","source":src,"session":h.out("s.json"),"dest":dest}),
        );
        assert_eq!(H::code(&r), want, "{dest} -> {r}");
        let r = h.call(json!({"op":"image","source":src,"dest":dest}));
        assert_eq!(H::code(&r), want, "{dest} -> {r}");
    }
    // the output root itself is not a valid target, and symlinks inside it are not followed
    let r =
        h.call(json!({"op":"recover_list","session":h.tmp.path().join("out").to_string_lossy()}));
    assert_eq!(H::code(&r), "forbidden");
    let outside = h.tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, h.tmp.path().join("out/link")).unwrap();
    let r = h.call(json!({"op":"recover_scan","source":src,"session":h.out("link/s.json")}));
    assert_eq!(H::code(&r), "forbidden", "{r}");
    assert!(!outside.join("s.json").exists());
}

#[test]
fn recovery_through_the_helper_is_read_only_and_works() {
    let mut h = harness(false, None, 0, 100);
    h.hello();
    // a disk image with one PDF in it
    let mut disk = vec![0u8; 2 << 20];
    let mut pdf = b"%PDF-1.4\n1 0 obj<</Type/Catalog>>endobj\n".to_vec();
    pdf.extend(vec![b'x'; 5000]);
    pdf.extend(b"\ntrailer<<>>\nstartxref\n0\n%%EOF\n");
    disk[512 * 100..512 * 100 + pdf.len()].copy_from_slice(&pdf);
    let img = h.out("src.img");
    std::fs::write(&img, &disk).unwrap();
    let src = json!({"kind":"image","path":img});
    let r = h.call(json!({"op":"recover_scan","source":src,"session":h.out("sess/s.json")}));
    assert_eq!(r["ok"], true, "{r}");
    let done = h.wait_job(r["result"]["job_id"].as_u64().unwrap());
    assert_eq!(done["status"], "completed", "{done}");
    assert_eq!(done["result"]["carved"], 1);
    let l = h.call(json!({"op":"recover_list","session":h.out("sess/s.json")}));
    assert_eq!(l["result"]["files"][0]["kind"], "pdf");
    assert!(l["result"]["files"][0].get("inline_data").is_none());
    let r = h.call(json!({"op":"recover_extract","source":src,"session":h.out("sess/s.json"),"dest":h.out("rec"),"verify_source":true}));
    let done = h.wait_job(r["result"]["job_id"].as_u64().unwrap());
    assert_eq!(done["status"], "completed", "{done}");
    assert_eq!(done["result"]["source_unchanged"], true);
    assert_eq!(done["result"]["extracted"], 1);
    let got: Vec<PathBuf> = std::fs::read_dir(h.out("rec"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(std::fs::read(&got[0]).unwrap(), pdf);
    assert_eq!(
        std::fs::read(&img).unwrap(),
        disk,
        "source image must be untouched"
    );
}

#[test]
fn recovery_may_read_the_system_disk_but_dest_on_it_is_refused() {
    let mut h = harness(true, None, 0, 100);
    h.hello();
    // read-only operations are allowed on any device id (mock path is /dev/sda: not readable here, so the job fails, but is not forbidden)
    let r = h.call(json!({"op":"recover_scan","source":{"kind":"device","device_id":"DISK-0"},"session":h.out("s.json")}));
    assert_eq!(r["ok"], true, "{r}");
    let done = h.wait_job(r["result"]["job_id"].as_u64().unwrap());
    assert_ne!(done["status"], "completed_with_errors");
    // destination below a mount point of the source device: refused synchronously
    let mut d = h.devs.lock().unwrap();
    d.iter_mut().find(|x| x.id == "DISK-1").unwrap().partitions =
        vec![voidforge_core::device::PartitionInfo {
            index: 1,
            mountpoints: vec![h.tmp.path().join("out").to_string_lossy().into_owned()],
            ..Default::default()
        }];
    drop(d);
    let r = h.call(json!({"op":"recover_extract","source":{"kind":"device","device_id":"DISK-1"},"session":h.out("s.json"),"dest":h.out("rec")}));
    assert_eq!(H::code(&r), "forbidden", "{r}");
    assert!(
        !Path::new(&h.out("rec")).exists(),
        "refusal must leave nothing behind"
    );
}

#[test]
fn abuse_resistance() {
    let mut h = harness(true, None, 0, 20);
    h.hello();
    // garbage does not break the session
    for g in [
        "",
        "   ",
        "not json",
        "{",
        "[]",
        "null",
        "{\"id\":1}",
        "{\"id\":-1,\"op\":\"ping\"}",
        "{\"id\":1.5,\"op\":\"ping\"}",
        "\u{0}\u{1}",
        "{\"op\":\"ping\"}",
    ] {
        h.raw(g);
    }
    let r = h.call(json!({"op":"ping"}));
    assert_eq!(r["ok"], true);
    // flooding is rate limited
    let mut limited = 0;
    for _ in 0..200 {
        h.raw(&json!({"id": 5, "op": "ping"}).to_string());
    }
    for _ in 0..200 {
        match h.read() {
            Some(v) if v["error"]["code"] == "rate_limited" => limited += 1,
            Some(_) => {}
            None => break,
        }
    }
    assert!(limited > 0, "expected rate limiting");
}

#[test]
fn oversized_request_closes_the_connection() {
    let mut h = harness(true, None, 0, 100);
    h.hello();
    let big = format!(
        "{{\"id\":7,\"op\":\"ping\",\"pad\":\"{}\"}}",
        "a".repeat(200_000)
    );
    h.raw(&big);
    let r = h.read().unwrap();
    assert_eq!(r["error"]["code"], "too_large");
    assert!(h.read().is_none());
}

#[test]
fn audit_log_records_rejections_and_verifies() {
    let mut h = harness(true, Some("DISK-9"), 0, 100);
    h.call(json!({"op":"ping"})); // unauthenticated
    h.hello();
    h.prepare_wipe("DISK-0");
    h.raw("garbage");
    let _ = h.call(json!({"op":"ping"}));
    let path = h.tmp.path().join("audit.jsonl");
    let n = AuditLog::verify(&path).unwrap();
    assert!(n >= 4, "{n}");
    let text = std::fs::read_to_string(path).unwrap();
    assert!(
        text.contains("unauthenticated") && text.contains("blocked") && text.contains("rejected")
    );
    let _ = &h.sh;
}

#[test]
fn inspect_proves_a_zeroed_image_and_streams_the_map() {
    let mut h = harness(false, None, 0, 100);
    h.hello();
    let img = h.out("z.img");
    std::fs::write(&img, vec![0u8; 4 << 20]).unwrap();
    let r = h.call(json!({"op":"inspect","source":{"kind":"image","path":img},"cells":64}));
    assert_eq!(r["ok"], true, "{r}");
    let done = h.wait_job(r["result"]["job_id"].as_u64().unwrap());
    assert_eq!(done["status"], "completed", "{done}");
    let rep = &done["result"]["report"];
    assert_eq!(rep["all_zero"], true);
    assert_eq!(rep["zero_percent"], 100.0);
    assert_eq!(rep["cells"].as_str().unwrap().len(), 64);
    // the streamed progress events carry the same cells, in order, with no gaps
    let mut map = String::new();
    for e in h.events.iter().filter(|e| e["data"]["phase"] == "inspect") {
        assert_eq!(
            e["data"]["cells_from"].as_u64().unwrap() as usize,
            map.len()
        );
        map.push_str(e["data"]["cells"].as_str().unwrap());
    }
    assert_eq!(map, rep["cells"].as_str().unwrap());
    // a stray byte is found and the proof is refused
    let mut d = vec![0u8; 4 << 20];
    d[3_000_001] = 9;
    std::fs::write(h.out("n.img"), &d).unwrap();
    let r =
        h.call(json!({"op":"inspect","source":{"kind":"image","path":h.out("n.img")},"cells":64}));
    let done = h.wait_job(r["result"]["job_id"].as_u64().unwrap());
    assert_eq!(done["result"]["report"]["all_zero"], false);
    assert_eq!(done["result"]["report"]["first_nonzero"], 3_000_001);
    // bounds
    let r =
        h.call(json!({"op":"inspect","source":{"kind":"image","path":h.out("n.img")},"cells":3}));
    assert_eq!(H::code(&r), "invalid_parameter");
}

#[test]
fn preview_returns_file_bytes_and_extraction_reports_progress() {
    let mut h = harness(false, None, 0, 100);
    h.hello();
    let mut disk = vec![0u8; 2 << 20];
    let mut pdf = b"%PDF-1.4\n1 0 obj<</Type/Catalog>>endobj\n".to_vec();
    pdf.extend(vec![b'x'; 5000]);
    pdf.extend(b"\ntrailer<<>>\nstartxref\n0\n%%EOF\n");
    disk[512 * 100..512 * 100 + pdf.len()].copy_from_slice(&pdf);
    let img = h.out("p.img");
    std::fs::write(&img, &disk).unwrap();
    let src = json!({"kind":"image","path":img});
    let sess = h.out("sess/p.json");
    let r = h.call(json!({"op":"recover_scan","source":src,"session":sess}));
    h.wait_job(r["result"]["job_id"].as_u64().unwrap());
    let l = h.call(json!({"op":"recover_list","session":sess}));
    let id = l["result"]["files"][0]["id"].as_u64().unwrap();
    let p = h.call(
        json!({"op":"recover_preview","source":src,"session":sess,"file_id":id,"max_bytes":16}),
    );
    assert_eq!(p["ok"], true, "{p}");
    assert_eq!(p["result"]["base64"], "JVBERi0xLjQKMSAwIG9iag=="); // "%PDF-1.4\n1 0 obj"
    assert_eq!(p["result"]["truncated"], true);
    let p = h.call(json!({"op":"recover_preview","source":src,"session":sess,"file_id":9999}));
    assert_eq!(H::code(&p), "not_found");
    let r = h.call(
        json!({"op":"recover_extract","source":src,"session":sess,"dest":h.out("rec2"),"ids":[id]}),
    );
    let done = h.wait_job(r["result"]["job_id"].as_u64().unwrap());
    assert_eq!(done["status"], "completed");
    assert!(h.events.iter().any(|e| e["data"]["phase"] == "extract"
        && e["data"]["files_done"] == 1
        && e["data"]["overall_percent"] == 100.0));
}

#[test]
fn shutdown_is_refused_unless_the_real_binary_enabled_it() {
    let mut h = harness(false, None, 0, 100);
    h.hello();
    let r = h.call(json!({"op":"shutdown"}));
    assert_eq!(H::code(&r), "forbidden");
    // `force` only matters once shutdown is enabled (the real binary); it is still refused here
    let r = h.call(json!({"op":"shutdown","force":true}));
    assert_eq!(H::code(&r), "forbidden");
    // but nothing else is accepted
    let r = h.call(json!({"op":"shutdown","force":true,"rm":"-rf"}));
    assert_eq!(H::code(&r), "bad_request");
    let r = h.call(json!({"op":"shutdown","force":"yes"}));
    assert_eq!(H::code(&r), "bad_request");
}
