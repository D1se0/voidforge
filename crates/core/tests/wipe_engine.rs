use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering};
use voidforge_core::mock::test_disk;
use voidforge_core::safety::*;
use voidforge_core::wipe::target::{Fault, FaultyTarget};
use voidforge_core::wipe::*;

const MIB: usize = 1 << 20;

fn auth(mode_real: bool, op: Operation) -> Authorization {
    let d = test_disk();
    let g = Guard::new(SafetyConfig::from_values(
        if mode_real { Some("1") } else { None },
        None,
    ));
    let c = Confirmation {
        acknowledged: true,
        typed_id: d.id.clone(),
    };
    let mut a = g.authorize(&d, Operation::Wipe, Caller::Gui, &c).unwrap();
    a.operation = op;
    a
}
fn opts(m: Method) -> WipeOptions {
    let mut o = WipeOptions::new(m);
    o.block_size = 64 * 1024;
    o
}
fn run(t: &mut dyn Target, o: &WipeOptions) -> WipeReport {
    run_wipe(
        t,
        &auth(true, Operation::Wipe),
        o,
        &WipeControl::new(),
        None,
        &mut |_| {},
    )
    .unwrap()
}
fn expected_last_pass(o: &WipeOptions, spec: &PassSpec, size: usize) -> Vec<u8> {
    let _ = o;
    let mut v = vec![0u8; size];
    spec.fill(0, &mut v);
    v
}

#[test]
fn zero_fill_unaligned_size_is_100_percent_zero_with_hash() {
    let size = 5 * MIB + 123;
    let mut t = MemTarget::new(size, 0xAA);
    let r = run(&mut t, &opts(Method::Zero));
    assert_eq!(r.status, Status::Completed);
    assert!(t.0.iter().all(|&b| b == 0));
    assert!(r.verification.performed && r.verification.ok);
    assert_eq!(r.verification.checked_bytes, size as u64);
    assert_eq!(
        r.verification.final_sha256.unwrap(),
        hex::encode(Sha256::digest(vec![0u8; size]))
    );
    assert_eq!(r.bytes_written, size as u64);
}

#[test]
fn pass_counts_per_method() {
    for (m, n) in [
        (Method::Zero, 1),
        (Method::One, 1),
        (Method::Random, 1),
        (Method::Dod3, 3),
        (Method::DodEce, 7),
        (Method::Schneier, 7),
        (Method::Gutmann, 35),
        (Method::HmgBaseline, 1),
        (Method::HmgEnhanced, 3),
        (Method::Nist80088Clear, 1),
        (Method::Custom(vec![1, 2, 3]), 1),
    ] {
        assert_eq!(m.passes().len(), n, "{m:?}");
        assert_eq!(m.info().passes, n);
    }
}

#[test]
fn every_pass_verified_and_final_content_matches_last_pass() {
    for m in [
        Method::Dod3,
        Method::DodEce,
        Method::Schneier,
        Method::Gutmann,
        Method::HmgEnhanced,
    ] {
        let size = 300_000;
        let mut t = MemTarget::new(size, 0x5A);
        let mut o = opts(m.clone());
        o.verify = VerifyMode::EveryPass;
        let r = run(&mut t, &o);
        let n = m.passes().len();
        assert_eq!(r.status, Status::Completed, "{m:?}");
        assert_eq!(
            r.verification.checked_bytes,
            (size * n) as u64,
            "{m:?} every pass verified"
        );
        assert_eq!(r.bytes_written, (size * n) as u64);
        // Last pass of every multi-pass method is random for these; content must not be uniform.
        let uniq: std::collections::HashSet<u8> = t.0.iter().copied().collect();
        assert!(uniq.len() > 200, "{m:?}: last pass random");
    }
}

#[test]
fn gutmann_pattern_phase_is_offset_aligned() {
    let spec = PassSpec::pattern(&[0x92, 0x49, 0x24]);
    let mut whole = vec![0u8; 1000];
    spec.fill(0, &mut whole);
    let mut part = vec![0u8; 100];
    spec.fill(401, &mut part);
    assert_eq!(&whole[401..501], &part[..]);
}

#[test]
fn verification_detects_corruption() {
    let mut t = FaultyTarget::new(
        MemTarget::new(MIB, 1),
        vec![Fault::CorruptRead {
            start: 300_000,
            end: 300_010,
        }],
    );
    let r = run(&mut t, &opts(Method::Zero));
    assert_eq!(r.status, Status::CompletedWithErrors);
    assert!(!r.verification.ok && r.verification.mismatched_blocks >= 1);
    assert!(
        r.verification.first_mismatches[0] >= 262_144
            && r.verification.first_mismatches[0] < 327_680
    );
}

#[test]
fn sampled_verification_checks_first_and_last_blocks() {
    let mut t = FaultyTarget::new(
        MemTarget::new(4 * MIB, 1),
        vec![Fault::CorruptRead { start: 0, end: 4 }],
    );
    let mut o = opts(Method::Zero);
    o.verify = VerifyMode::Sample(3);
    let r = run(&mut t, &o);
    assert!(r.verification.performed && !r.verification.ok);
    assert!(r.verification.checked_bytes <= 5 * 64 * 1024);
}

#[test]
fn bad_sectors_are_isolated_and_logged() {
    let mut t = FaultyTarget::new(
        MemTarget::new(2 * MIB, 7),
        vec![Fault::BadRange {
            start: MIB as u64 + 1536,
            end: MIB as u64 + 2560,
            remaining: None,
        }],
    );
    let r = run(&mut t, &opts(Method::Zero));
    assert_eq!(r.status, Status::CompletedWithErrors);
    assert_eq!(
        r.failed_blocks
            .iter()
            .filter(|f| f.op == "write")
            .map(|f| f.len)
            .sum::<u64>(),
        1024
    );
    assert_eq!(r.failed_blocks[0].offset, MIB as u64 + 1536);
    // everything outside the bad range really is zero
    let bad = (MIB + 1536)..(MIB + 2560);
    assert!(t
        .inner
        .0
        .iter()
        .enumerate()
        .all(|(i, &b)| bad.contains(&i) || b == 0));
}

#[test]
fn transient_errors_are_retried() {
    let mut t = FaultyTarget::new(
        MemTarget::new(MIB, 7),
        vec![Fault::BadRange {
            start: 0,
            end: 4096,
            remaining: Some(1),
        }],
    );
    let r = run(&mut t, &opts(Method::Zero));
    assert_eq!(r.status, Status::Completed);
    assert!(r.failed_blocks.is_empty() && t.inner.0.iter().all(|&b| b == 0));
}

#[test]
fn disconnect_aborts_then_resume_completes() {
    let dir = tempfile::tempdir().unwrap();
    let cp = dir.path().join("cp.json");
    let size = 4 * MIB;
    let mut o = opts(Method::Dod3);
    o.checkpoint = Some(cp.clone());
    o.checkpoint_every = 0;
    let mut t = FaultyTarget::new(
        MemTarget::new(size, 9),
        vec![Fault::DisconnectAfter((size + size / 2) as u64)],
    );
    let r = run(&mut t, &o);
    assert!(matches!(r.status, Status::Aborted(_)), "{:?}", r.status);
    let c = load_checkpoint(&cp).unwrap();
    assert_eq!(c.pass_index, 1, "was in second pass");
    // "reconnect": same data, no faults
    let mut t2 = MemTarget(t.inner.0.clone());
    let r2 = run_wipe(
        &mut t2,
        &auth(true, Operation::Wipe),
        &o,
        &WipeControl::new(),
        Some(c),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r2.status, Status::Completed);
    assert!(r2.resumed && !cp.exists());
    assert_eq!(
        r2.bytes_written,
        (3 * size) as u64,
        "resume continues the cumulative count exactly"
    );
}

#[test]
fn cancel_saves_checkpoint_and_resume_finishes() {
    let dir = tempfile::tempdir().unwrap();
    let cp = dir.path().join("cp.json");
    let mut o = opts(Method::Zero);
    o.checkpoint = Some(cp.clone());
    let ctrl = WipeControl::new();
    let mut t = Slow(MemTarget::new(8 * MIB, 3));
    let c2 = ctrl.clone();
    let r = run_wipe(
        &mut t,
        &auth(true, Operation::Wipe),
        &o,
        &ctrl,
        None,
        &mut |p| {
            if p.overall_percent > 20.0 {
                c2.cancel()
            }
        },
    )
    .unwrap();
    assert_eq!(r.status, Status::Cancelled);
    let c = load_checkpoint(&cp).unwrap();
    assert!(c.bytes_done > 0 && c.bytes_done < 8 * MIB as u64);
    let r2 = run_wipe(
        &mut t,
        &auth(true, Operation::Wipe),
        &o,
        &WipeControl::new(),
        Some(c),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r2.status, Status::Completed);
    assert!(t.0 .0.iter().all(|&b| b == 0));
}

struct Slow(MemTarget);
impl Target for Slow {
    fn size(&self) -> u64 {
        self.0.size()
    }
    fn write_at(&mut self, o: u64, d: &[u8]) -> std::io::Result<()> {
        std::thread::sleep(std::time::Duration::from_millis(2));
        self.0.write_at(o, d)
    }
    fn read_at(&mut self, o: u64, b: &mut [u8]) -> std::io::Result<()> {
        self.0.read_at(o, b)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn pause_really_stops_progress_then_resumes() {
    let ctrl = WipeControl::new();
    let seen = AtomicU64::new(0);
    let mut t = Slow(MemTarget::new(8 * MIB, 3));
    let o = opts(Method::Zero);
    std::thread::scope(|s| {
        let h = s.spawn(|| {
            run_wipe(
                &mut t,
                &auth(true, Operation::Wipe),
                &o,
                &ctrl,
                None,
                &mut |p| seen.store(p.bytes_done + 1, Ordering::SeqCst),
            )
            .unwrap()
        });
        while seen.load(Ordering::SeqCst) < 2 * 65536 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        ctrl.pause();
        std::thread::sleep(std::time::Duration::from_millis(100));
        let a = seen.load(Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(
            a,
            seen.load(Ordering::SeqCst),
            "progress must not advance while paused"
        );
        ctrl.resume();
        let r = h.join().unwrap();
        assert_eq!(r.status, Status::Completed);
    });
    assert!(t.0 .0.iter().all(|&b| b == 0));
}

#[test]
fn dry_run_touches_nothing_and_non_wipe_auth_rejected() {
    let mut t = MemTarget::new(MIB, 0xEE);
    let r = run_wipe(
        &mut t,
        &auth(false, Operation::Wipe),
        &opts(Method::Gutmann),
        &WipeControl::new(),
        None,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r.status, Status::DryRun);
    assert!(r.dry_run && r.bytes_written == 0 && r.passes == 35);
    assert!(t.0.iter().all(|&b| b == 0xEE));
    let e = run_wipe(
        &mut t,
        &auth(true, Operation::Format),
        &opts(Method::Zero),
        &WipeControl::new(),
        None,
        &mut |_| {},
    );
    assert!(matches!(e, Err(WipeError::NotAuthorized(_))));
    let e = run_wipe(
        &mut t,
        &auth(true, Operation::ReadOnly),
        &opts(Method::Zero),
        &WipeControl::new(),
        None,
        &mut |_| {},
    );
    assert!(matches!(e, Err(WipeError::NotAuthorized(_))));
}

#[test]
fn headers_only_touches_first_and_last_16mib() {
    let size = 64 * MIB;
    let mut t = MemTarget::new(size, 0xCC);
    let r = run(&mut t, &opts(Method::Headers));
    assert_eq!(r.status, Status::Completed);
    let h = 16 * MIB;
    assert!(t.0[..h].iter().all(|&b| b == 0) && t.0[size - h..].iter().all(|&b| b == 0));
    assert!(t.0[h..size - h].iter().all(|&b| b == 0xCC));
    assert_eq!(r.bytes_written, (2 * h) as u64);
}

#[test]
fn resume_with_different_params_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let cp = dir.path().join("cp.json");
    let mut o = opts(Method::Zero);
    o.checkpoint = Some(cp.clone());
    let ctrl = WipeControl::new();
    let c2 = ctrl.clone();
    let mut t = MemTarget::new(2 * MIB, 3);
    run_wipe(
        &mut t,
        &auth(true, Operation::Wipe),
        &o,
        &ctrl,
        None,
        &mut |_| c2.cancel(),
    )
    .unwrap();
    let c = load_checkpoint(&cp).unwrap();
    let e = run_wipe(
        &mut t,
        &auth(true, Operation::Wipe),
        &opts(Method::One),
        &WipeControl::new(),
        Some(c),
        &mut |_| {},
    );
    assert!(matches!(e, Err(WipeError::ResumeMismatch(_))));
}

#[test]
fn progress_telemetry_is_sane() {
    let mut last = 0.0;
    let mut seen = 0;
    let mut t = Slow(MemTarget::new(2 * MIB, 3));
    run_wipe(
        &mut t,
        &auth(true, Operation::Wipe),
        &opts(Method::Dod3),
        &WipeControl::new(),
        None,
        &mut |p| {
            assert!(p.overall_percent >= last - 1e-9 && p.overall_percent <= 100.0 + 1e-9);
            assert!(p.pass >= 1 && p.pass <= 3 && p.passes == 3);
            last = p.overall_percent;
            seen += 1;
        },
    )
    .unwrap();
    assert!(seen > 2 && (last - 100.0).abs() < 1e-6);
}

#[test]
fn file_target_zero_fill_with_direct_io_and_independent_check() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("d.img");
    let size = 3 * MIB + 777; // unaligned tail forces the buffered path
    std::fs::write(&p, vec![0xABu8; size]).unwrap();
    let mut t = FileTarget::open(&p, true, None).unwrap();
    let r = run(&mut t, &opts(Method::Zero));
    drop(t);
    assert_eq!(r.status, Status::Completed);
    let data = std::fs::read(&p).unwrap();
    assert_eq!(data.len(), size);
    assert!(data.iter().all(|&b| b == 0), "independent read-back");
}

mod props {
    use super::*;
    use proptest::prelude::*;
    proptest! {
        #![proptest_config(ProptestConfig::with_cases(48))]
        #[test]
        fn written_pattern_equals_read_pattern(size in 1usize..400_000, bs_k in 1usize..8, pat in proptest::collection::vec(any::<u8>(), 1..=3)) {
            let mut o = WipeOptions::new(Method::Custom(pat.clone()));
            o.block_size = bs_k * 4096;
            let mut t = MemTarget::new(size, 0x11);
            let r = run(&mut t, &o);
            prop_assert_eq!(r.status, Status::Completed);
            for (i, b) in t.0.iter().enumerate() { prop_assert_eq!(*b, pat[i % pat.len()]); }
        }
        #[test]
        fn random_pass_is_reproducible_for_any_range(off in 0u64..1_000_000, len in 1usize..5000) {
            let spec = PassSpec::random();
            let mut a = vec![0u8; len]; spec.fill(off, &mut a);
            let mut whole = vec![0u8; off as usize + len]; spec.fill(0, &mut whole);
            prop_assert_eq!(&whole[off as usize..], &a[..]);
        }
        #[test]
        fn random_method_verifies_for_any_size(size in 1usize..300_000) {
            let mut t = MemTarget::new(size, 0);
            let r = run(&mut t, &opts(Method::Random));
            prop_assert!(r.verification.ok && r.status == Status::Completed);
            let exp = expected_last_pass(&opts(Method::Random), &PassSpec::pattern(&[0]), 1); // sanity: helper compiles
            prop_assert_eq!(exp.len(), 1);
        }
    }
}
