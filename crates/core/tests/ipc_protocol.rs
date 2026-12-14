use proptest::prelude::*;
use voidforge_core::ipc::protocol::*;

fn valid_samples() -> Vec<String> {
    let src = r#"{"kind":"image","path":"/home/u/a.img"}"#;
    vec![
        r#"{"id":1,"op":"hello","token":"abcdefabcdefabcdefabcdefabcdefabcdef","client":"gui","version":1}"#.into(),
        r#"{"id":2,"op":"ping"}"#.into(),
        r#"{"id":3,"op":"list_devices"}"#.into(),
        r#"{"id":4,"op":"prepare","action":{"kind":"wipe","device_id":"DISK-1","method":"gutmann","verify":"sample:50","block_size":1048576,"release":true,"cert_dir":"/home/u/certs"}}"#.into(),
        r#"{"id":5,"op":"prepare","action":{"kind":"format","device_id":"LOOP-0","table":"gpt","parts":["ntfs:1024:Docs:cluster=8","exfat:rest:Media"],"full":false}}"#.into(),
        r#"{"id":6,"op":"prepare","action":{"kind":"format","device_id":"DISK-2","template":"usb-universal"}}"#.into(),
        r#"{"id":7,"op":"execute","confirm_id":"0123456789abcdef0123456789abcdef","acknowledged":true,"typed":"DISK-1"}"#.into(),
        r#"{"id":8,"op":"cancel","job_id":3}"#.into(),
        r#"{"id":9,"op":"jobs"}"#.into(),
        format!(r#"{{"id":10,"op":"image","source":{src},"dest":"/home/u/out.img"}}"#),
        format!(r#"{{"id":11,"op":"recover_scan","source":{src},"session":"/home/u/s.json","types":["jpg","pdf"]}}"#),
        r#"{"id":12,"op":"recover_list","session":"/home/u/s.json"}"#.into(),
        format!(r#"{{"id":13,"op":"recover_extract","source":{src},"session":"/home/u/s.json","dest":"/home/u/rec","ids":[1,2,3],"min_quality":50,"keep_paths":true,"verify_source":true}}"#),
    ]
}

#[test]
fn every_documented_request_parses() {
    for (i, s) in valid_samples().iter().enumerate() {
        let e = parse_line(s.as_bytes()).unwrap_or_else(|e| panic!("sample {i}: {e}: {s}"));
        assert_eq!(e.id as usize, i + 1);
    }
}

#[test]
fn identifiers_are_strict() {
    for ok in ["DISK-0", "DISK-12", "LOOP-3", "DISK-999999"] {
        assert!(valid_device_id(ok), "{ok}");
    }
    for bad in [
        "",
        "DISK",
        "DISK-",
        "disk-1",
        "DISK-1 ",
        "DISK-1\n",
        "DISK--1",
        "DISK-1234567",
        "/dev/sda",
        "PHYSICALDRIVE0",
        "IMG-X",
        "DISK-1;ls",
        "DISK-１",
        "DISK-0x1",
        "../DISK-1",
    ] {
        assert!(!valid_device_id(bad), "{bad:?}");
    }
}

#[test]
fn paths_are_strict() {
    for ok in ["/home/u/out", "C:\\Users\\u\\out", "C:/Users/u", "/a b/c"] {
        assert!(validate_path(ok, "p").is_ok(), "{ok}");
    }
    for bad in [
        "",
        "relative",
        "./x",
        "../x",
        "/a/../b",
        "/a/..",
        "C:\\a\\..\\b",
        "/a\0b",
        "/a\nb",
        "\\\\server\\share",
        "\\\\.\\PHYSICALDRIVE0",
        "~/x",
    ] {
        assert!(validate_path(bad, "p").is_err(), "{bad:?}");
    }
    assert!(validate_path(&format!("/{}", "a".repeat(5000)), "p").is_err());
}

#[test]
fn field_limits() {
    let line = |s: &str| parse_line(s.as_bytes());
    let w = |extra: &str| {
        format!(
            r#"{{"id":1,"op":"prepare","action":{{"kind":"wipe","device_id":"DISK-1","method":"zero","verify":"none"{extra}}}}}"#
        )
    };
    assert!(line(&w("")).is_ok());
    for bad in [
        r#","block_size":100"#,
        r#","block_size":3000000"#,
        r#","block_size":134217728"#,
        r#","block_size":-1"#,
        r#","release":"yes""#,
    ] {
        assert!(line(&w(bad)).is_err(), "{bad}");
    }
    for v in ["sample:0", "sample:1000000", "sample:x", "all", "LAST", ""] {
        assert!(parse_verify(v).is_err(), "{v}");
    }
    assert!(
        parse_method("pattern:AB").is_ok()
            && parse_method("nonsense").is_err()
            && parse_method("zero\n").is_err()
    );
    // huge, deeply nested and duplicate-key inputs are only errors, never panics
    assert!(line(&format!("{}{}", "[".repeat(100_000), "]".repeat(100_000))).is_err());
    assert!(
        line(r#"{"id":1,"id":2,"op":"ping"}"#).is_ok()
            || line(r#"{"id":1,"id":2,"op":"ping"}"#).is_err()
    );
    assert_eq!(
        line(&format!(
            "{{\"id\":1,\"op\":\"ping\",\"x\":\"{}\"}}",
            "a".repeat(MAX_LINE)
        )),
        Err(ProtoError::TooLarge)
    );
    assert_eq!(peek_id(br#"{"id":42,"op":"nope"}"#), Some(42));
    assert_eq!(peek_id(b"garbage"), None);
}

#[test]
fn no_way_to_ask_for_an_override() {
    // the schema has no such field anywhere: denied by deny_unknown_fields at every level
    for s in valid_samples() {
        let mut v: serde_json::Value = serde_json::from_str(&s).unwrap();
        v["override_system"] = true.into();
        assert!(parse_line(v.to_string().as_bytes()).is_err(), "{s}");
        if let Some(a) = v.get_mut("action") {
            a["i_know_what_im_doing"] = true.into();
            assert!(parse_line(v.to_string().as_bytes()).is_err());
        }
    }
}

/// Deterministic mutation fuzzing: byte flips, insertions, truncations, splices and token swaps on valid requests.
/// Nothing may panic, and whatever parses must re-validate and serialise to something that parses to the same request.
#[test]
fn mutation_fuzz_never_panics_and_accepted_inputs_are_stable() {
    let seeds = valid_samples();
    let mut x: u64 = 0x9E3779B97F4A7C15;
    let mut rnd = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let tokens: [&[u8]; 12] = [
        b"\"",
        b"{",
        b"}",
        b"\\",
        b"null",
        b"\0",
        b"/../",
        b"DISK-0",
        b"\xff\xfe",
        b"9999999999999999999",
        b"\"op\"",
        b"\n",
    ];
    let mut accepted = 0;
    for _ in 0..200_000 {
        let mut b = seeds[(rnd() % seeds.len() as u64) as usize]
            .clone()
            .into_bytes();
        for _ in 0..(1 + rnd() % 4) {
            if b.is_empty() {
                break;
            }
            let i = (rnd() % b.len() as u64) as usize;
            match rnd() % 6 {
                0 => b[i] ^= 1 << (rnd() % 8),
                1 => b[i] = rnd() as u8,
                2 => {
                    let t = tokens[(rnd() % tokens.len() as u64) as usize];
                    b.splice(i..i, t.iter().copied());
                }
                3 => b.truncate(i),
                4 => {
                    let j = (rnd() % b.len() as u64) as usize;
                    let chunk: Vec<u8> = b[j..(j + 8).min(b.len())].to_vec();
                    b.splice(i..i, chunk);
                }
                _ => {
                    b.remove(i);
                }
            }
        }
        if let Ok(e) = parse_line(&b) {
            accepted += 1;
            assert!(e.req.validate().is_ok());
            let again = serde_json::to_string(&e.req).unwrap();
            let mut v: serde_json::Value = serde_json::from_str(&again).unwrap();
            v["id"] = e.id.into();
            assert_eq!(parse_line(v.to_string().as_bytes()).unwrap().req, e.req);
        }
    }
    assert!(
        accepted > 100,
        "mutations should still produce some valid requests ({accepted})"
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]
    #[test]
    fn arbitrary_bytes_never_panic(b in proptest::collection::vec(any::<u8>(), 0..3000)) {
        let _ = parse_line(&b);
        let _ = peek_id(&b);
    }
    #[test]
    fn arbitrary_json_values_never_panic(s in "\\PC{0,400}") {
        let _ = parse_line(s.as_bytes());
        let _ = parse_line(format!("{{\"id\":1,\"op\":\"{s}\"}}").as_bytes());
        let _ = parse_line(format!("{{\"id\":1,\"op\":\"prepare\",\"action\":{{\"kind\":\"format\",\"device_id\":\"DISK-1\",\"table\":\"gpt\",\"parts\":[\"{s}\"]}}}}").as_bytes());
    }
    #[test]
    fn only_wellformed_device_ids_pass(s in "\\PC{0,20}") {
        if valid_device_id(&s) {
            prop_assert!(s.is_ascii() && s.len() <= 11 && !s.contains(|c: char| c.is_whitespace() || c == '/' || c == '\\'));
        }
    }
    #[test]
    fn paths_with_dotdot_or_controls_never_validate(a in "[a-z]{0,8}", b in "[a-z]{0,8}") {
        let dotdot = format!("/{a}/../{b}");
        let ctl = format!("/{a}\n{b}");
        prop_assert!(validate_path(&dotdot, "p").is_err());
        prop_assert!(validate_path(&ctl, "p").is_err());
    }
}

#[test]
fn inspect_and_preview_requests_are_bounded() {
    use voidforge_core::ipc::protocol::parse_line;
    let ok = |s: &str| parse_line(s.as_bytes()).is_ok();
    assert!(ok(
        r#"{"id":1,"op":"inspect","source":{"kind":"device","device_id":"DISK-1"}}"#
    ));
    assert!(ok(
        r#"{"id":1,"op":"inspect","source":{"kind":"image","path":"/tmp/a.img"},"cells":8192,"hash":false}"#
    ));
    assert!(!ok(
        r#"{"id":1,"op":"inspect","source":{"kind":"device","device_id":"DISK-1"},"cells":8193}"#
    ));
    assert!(!ok(
        r#"{"id":1,"op":"inspect","source":{"kind":"device","device_id":"DISK-1"},"cells":15}"#
    ));
    assert!(!ok(
        r#"{"id":1,"op":"inspect","source":{"kind":"device","device_id":"/dev/sda"}}"#
    ));
    assert!(!ok(
        r#"{"id":1,"op":"inspect","source":{"kind":"device","device_id":"DISK-1"},"override_system":true}"#
    ));
    assert!(ok(
        r#"{"id":1,"op":"recover_preview","source":{"kind":"device","device_id":"LOOP-0"},"session":"/tmp/s.json","file_id":3}"#
    ));
    assert!(!ok(
        r#"{"id":1,"op":"recover_preview","source":{"kind":"device","device_id":"LOOP-0"},"session":"/tmp/s.json","file_id":3,"max_bytes":2000000}"#
    ));
    assert!(!ok(
        r#"{"id":1,"op":"recover_preview","source":{"kind":"device","device_id":"LOOP-0"},"session":"../s.json","file_id":3}"#
    ));
}

#[test]
fn health_and_hw_report_requests_are_strict() {
    let ok = |s: &str| parse_line(s.as_bytes()).is_ok();
    assert!(ok(r#"{"id":1,"op":"health","device_id":"DISK-1"}"#));
    assert!(ok(r#"{"id":1,"op":"hw_report","device_id":"LOOP-0"}"#));
    assert!(ok(
        r#"{"id":1,"op":"hw_report","device_id":"DISK-1","out_dir":"/home/u/VoidForge/reports"}"#
    ));
    assert!(!ok(r#"{"id":1,"op":"health","device_id":"/dev/sda"}"#));
    assert!(!ok(
        r#"{"id":1,"op":"health","device_id":"DISK-1","override_system":true}"#
    ));
    assert!(!ok(
        r#"{"id":1,"op":"hw_report","device_id":"DISK-1","out_dir":"../../etc"}"#
    ));
    assert!(!ok(r#"{"id":1,"op":"health"}"#));
}
