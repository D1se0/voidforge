use std::path::{Path, PathBuf};
use voidforge_core::audit::{AuditLog, NewEntry};
use voidforge_core::device::{Bus, DeviceInfo};
use voidforge_core::format::{self, parse_part, template, FormatPlan, TableKind, TargetOs};
use voidforge_core::platform::{release_device, system_provider, SystemRunner};
use voidforge_core::safety::{
    Authorization, Caller, Confirmation, Guard, Mode, Operation, SafetyConfig, SafetyError,
    ENV_ALLOW,
};
use voidforge_core::watch::Watcher;
use voidforge_core::wipe::cert::Certificate;
use voidforge_core::wipe::engine::*;
use voidforge_core::wipe::files::{shred_path, wipe_free_space, ShredReport};
#[cfg(not(windows))]
use voidforge_core::wipe::hw;
#[cfg(not(windows))]
#[cfg(not(windows))]
use voidforge_core::wipe::hw::HwMethod;
use voidforge_core::wipe::{FileTarget, Method, NullTarget, Target};

mod recover_cmd;

struct Args(Vec<String>);
impl Args {
    fn flag(&self, n: &str) -> bool {
        self.0.iter().any(|a| a == n)
    }
    fn opt(&self, n: &str) -> Option<String> {
        self.0
            .iter()
            .position(|a| a == n)
            .and_then(|i| self.0.get(i + 1))
            .cloned()
    }
    fn positional(&self) -> Option<String> {
        self.0
            .iter()
            .skip(1)
            .find(|a| !a.starts_with("--"))
            .cloned()
    }
}

fn with_protection(d: &DeviceInfo) -> serde_json::Value {
    let mut v = serde_json::to_value(d).expect("serialisable");
    let reasons = d.protection_reasons();
    v["protected"] = (!reasons.is_empty()).into();
    v["protection_reasons"] = serde_json::to_value(reasons).expect("serialisable");
    v
}

fn fail(msg: &str, json: bool, code: i32) -> ! {
    if json {
        println!("{}", serde_json::json!({ "event": "error", "error": msg }));
    } else {
        eprintln!("error: {msg}");
    }
    std::process::exit(code);
}

fn parse_size(s: &str) -> Result<usize, String> {
    let l = s.trim().to_ascii_lowercase();
    let (n, m) = match l.chars().last() {
        Some('k') => (&l[..l.len() - 1], 1 << 10),
        Some('m') => (&l[..l.len() - 1], 1 << 20),
        Some('g') => (&l[..l.len() - 1], 1 << 30),
        _ => (&l[..], 1),
    };
    n.parse::<usize>()
        .map(|v| v * m)
        .map_err(|_| format!("bad size '{s}'"))
}

fn parse_verify(s: &str) -> Result<VerifyMode, String> {
    match s {
        "none" => Ok(VerifyMode::None),
        "last" => Ok(VerifyMode::LastPass),
        "every" => Ok(VerifyMode::EveryPass),
        o => o
            .strip_prefix("sample:")
            .and_then(|n| n.parse().ok())
            .map(VerifyMode::Sample)
            .ok_or_else(|| format!("bad --verify '{o}' (none|last|every|sample:N)")),
    }
}

/// A device id/path known to the OS, or a raw image file.
fn resolve(arg: &str) -> Result<DeviceInfo, String> {
    let p = Path::new(arg);
    if p.is_file() {
        let abs = p.canonicalize().map_err(|e| e.to_string())?;
        let size = std::fs::metadata(&abs).map_err(|e| e.to_string())?.len();
        let stem = abs
            .file_stem()
            .map(|s| s.to_string_lossy().to_ascii_uppercase())
            .unwrap_or_default();
        return Ok(DeviceInfo {
            id: format!("IMG-{stem}"),
            path: abs.to_string_lossy().into_owned(),
            model: "Disk image".into(),
            serial: None,
            size_bytes: size,
            bus: Bus::Image,
            rotational: None,
            removable: false,
            partitions: vec![],
            os_system_flag: false,
        });
    }
    system_provider().get(arg).map_err(|e| e.to_string())
}

fn audit_path(a: &Args) -> PathBuf {
    a.opt("--audit-log")
        .or_else(|| std::env::var("VOIDFORGE_AUDIT_LOG").ok())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("voidforge-audit.jsonl"))
}

fn audit(
    log: &mut Option<AuditLog>,
    dev: &DeviceInfo,
    op: &str,
    method: &str,
    mode: &str,
    result: &str,
    details: serde_json::Value,
) {
    if let Some(l) = log.as_mut() {
        let _ = l.append(NewEntry {
            device_id: &dev.id,
            device_path: &dev.path,
            operation: op,
            method,
            mode,
            result,
            details,
        });
    }
}

fn mode_str(m: Mode) -> &'static str {
    match m {
        Mode::DryRun => "dry-run",
        Mode::Real => "real",
        Mode::ReadOnly => "read-only",
    }
}

fn cmd_wipe(a: &Args) {
    let json = a.flag("--json");
    let e = |m: &str| -> ! { fail(m, json, 1) };
    let dev_arg = a
        .opt("--device")
        .unwrap_or_else(|| e("--device is required"));
    let method = Method::parse(&a.opt("--method").unwrap_or_else(|| "zero".into()))
        .unwrap_or_else(|m| e(&m));
    let verify = parse_verify(&a.opt("--verify").unwrap_or_else(|| {
        if a.flag("--verify") {
            "last".into()
        } else {
            "none".into()
        }
    }))
    .unwrap_or_else(|m| e(&m));
    let verify = if a.opt("--verify").is_none() && a.flag("--verify") {
        VerifyMode::LastPass
    } else {
        verify
    };
    let mut opts = WipeOptions::new(method.clone());
    opts.verify = verify;
    if let Some(b) = a.opt("--block-size") {
        opts.block_size = parse_size(&b).unwrap_or_else(|m| e(&m));
    }
    let mut cfg = SafetyConfig::from_env();
    cfg.cli_assume_yes = a.flag("--yes");
    cfg.override_system = a.flag("--i-know-what-im-doing");
    let guard = Guard::new(cfg);
    let mut dev = resolve(&dev_arg).unwrap_or_else(|m| e(&m));
    let conf = Confirmation {
        acknowledged: a.opt("--confirm").is_some(),
        typed_id: a.opt("--confirm").unwrap_or_default(),
    };
    let mut log = AuditLog::open(audit_path(a)).ok();

    let mut release_needed = false;
    let mut auth: Authorization = match guard.authorize(&dev, Operation::Wipe, Caller::Cli, &conf) {
        Ok(x) => x,
        Err(SafetyError::Protected { .. }) if a.flag("--release") && dev.releasable() => {
            release_needed = true;
            guard
                .authorize(&dev.without_mounts(), Operation::Wipe, Caller::Cli, &conf)
                .unwrap_or_else(|x| e(&x.to_string()))
        }
        Err(x) => {
            audit(
                &mut log,
                &dev,
                "wipe",
                opts.method.info().id,
                "blocked",
                &x.to_string(),
                serde_json::json!({}),
            );
            e(&x.to_string())
        }
    };
    let mode = mode_str(auth.mode);
    if release_needed {
        let r = release_device(&SystemRunner, &auth, &dev).unwrap_or_else(|x| e(&x.to_string()));
        if !json {
            eprintln!("release: {}", r.join("; "));
        }
        audit(
            &mut log,
            &dev,
            "release",
            "-",
            mode,
            "ok",
            serde_json::json!({ "commands": r }),
        );
        if auth.mode == Mode::Real {
            // Re-list and re-authorise strictly: the device must now be free of any protection.
            dev = resolve(&dev_arg).unwrap_or_else(|m| e(&m));
            auth = guard
                .authorize(&dev, Operation::Wipe, Caller::Cli, &conf)
                .unwrap_or_else(|x| e(&x.to_string()));
        }
    }
    audit(
        &mut log,
        &dev,
        "wipe",
        opts.method.info().id,
        mode,
        "started",
        serde_json::json!({ "verify": format!("{:?}", opts.verify), "block_size": opts.block_size }),
    );

    let cp_path =
        PathBuf::from(a.opt("--checkpoint").unwrap_or_else(|| {
            format!("voidforge-{}.checkpoint.json", dev.id.to_ascii_lowercase())
        }));
    let resume = if a.flag("--resume") {
        Some(load_checkpoint(&cp_path).unwrap_or_else(|x| e(&x.to_string())))
    } else {
        None
    };
    opts.checkpoint = (auth.mode == Mode::Real).then(|| cp_path.clone());

    let ctrl = WipeControl::new();
    let c2 = ctrl.clone();
    let _ = ctrlc::set_handler(move || c2.cancel());

    let mut target: Box<dyn Target> = if auth.mode == Mode::Real {
        Box::new(
            FileTarget::open(
                Path::new(&auth.device_path),
                !a.flag("--no-direct"),
                Some(dev.size_bytes),
            )
            .unwrap_or_else(|x| e(&format!("cannot open {}: {x}", auth.device_path))),
        )
    } else {
        Box::new(NullTarget(dev.size_bytes))
    };
    let mut cb = |p: &Progress| {
        if json {
            println!(
                "{}",
                serde_json::json!({ "event": "progress", "progress": p })
            );
        } else {
            eprint!(
                "\r[{}/{}] {:?} {:5.1}%  {:7.1} MB/s  ETA {}s   ",
                p.pass,
                p.passes,
                p.phase,
                p.overall_percent,
                p.mb_per_s,
                p.eta_secs.unwrap_or(0)
            );
        }
    };
    let report = run_wipe(target.as_mut(), &auth, &opts, &ctrl, resume, &mut cb)
        .unwrap_or_else(|x| e(&x.to_string()));
    if !json {
        eprintln!();
    }
    audit(
        &mut log,
        &dev,
        "wipe",
        &report.method,
        mode,
        &format!("{:?}", report.status),
        serde_json::json!({ "bytes_written": report.bytes_written, "verification_ok": report.verification.ok, "sha256": report.verification.final_sha256, "failed_blocks": report.failed_blocks.len() }),
    );

    let key = std::env::var("VOIDFORGE_CERT_KEY").ok();
    let cert = Certificate::new(&dev, &report, key.as_deref().map(str::as_bytes));
    if let Some(p) = a.opt("--cert") {
        std::fs::write(
            &p,
            serde_json::to_string_pretty(&cert).expect("serialisable"),
        )
        .unwrap_or_else(|x| e(&x.to_string()));
        if a.flag("--cert-pdf") {
            std::fs::write(Path::new(&p).with_extension("pdf"), cert.to_pdf())
                .unwrap_or_else(|x| e(&x.to_string()));
        }
    }
    if json {
        println!(
            "{}",
            serde_json::json!({ "event": "report", "report": report })
        );
    } else {
        println!(
            "{:?}: {} pass(es), {} bytes, {:.1} MB/s, verification ok={} sha256={}",
            report.status,
            report.passes,
            report.bytes_written,
            report.avg_mb_per_s,
            report.verification.ok,
            report
                .verification
                .final_sha256
                .clone()
                .unwrap_or_else(|| "-".into())
        );
    }
    std::process::exit(match report.status {
        Status::Completed | Status::DryRun => 0,
        Status::CompletedWithErrors => 3,
        Status::Cancelled | Status::Aborted(_) => 4,
    });
}

fn cmd_format(a: &Args) {
    let json = a.flag("--json");
    let e = |m: &str| -> ! { fail(m, json, 1) };
    let dev_arg = a
        .opt("--device")
        .unwrap_or_else(|| e("--device is required"));
    let mut plan: FormatPlan = if let Some(t) = a.opt("--template") {
        template(&t).unwrap_or_else(|| {
            e("unknown template (usb-universal|linux-disk|windows-disk|bootable-usb)")
        })
    } else {
        let table = match a.opt("--table").unwrap_or_else(|| "gpt".into()).as_str() {
            "gpt" => TableKind::Gpt,
            "mbr" | "dos" => TableKind::Mbr,
            o => e(&format!("unknown table '{o}' (gpt|mbr)")),
        };
        let parts: Vec<_> =
            a.0.windows(2)
                .filter(|w| w[0] == "--part")
                .map(|w| parse_part(&w[1]).unwrap_or_else(|x| e(&x.to_string())))
                .collect();
        FormatPlan::new(table, parts)
    };
    plan.quick = !a.flag("--full");
    // what happens to the new volumes: --mount (Linux: under /run/media/<user>; Windows: drive letter), --no-mount, or leave it to the OS
    let after = match (a.flag("--mount"), a.flag("--no-mount")) {
        (true, true) => e("--mount and --no-mount exclude each other"),
        (true, false) => format::AfterFormat::Mount(format::MountAs::from_env()),
        (false, true) => format::AfterFormat::KeepUnmounted,
        (false, false) => format::AfterFormat::Leave,
    };
    let os = if cfg!(windows) {
        TargetOs::Windows
    } else {
        TargetOs::Linux
    };

    let mut cfg = SafetyConfig::from_env();
    cfg.cli_assume_yes = a.flag("--yes");
    cfg.override_system = a.flag("--i-know-what-im-doing");
    let guard = Guard::new(cfg);
    let mut dev = resolve(&dev_arg).unwrap_or_else(|m| e(&m));
    let conf = Confirmation {
        acknowledged: a.opt("--confirm").is_some(),
        typed_id: a.opt("--confirm").unwrap_or_default(),
    };
    let mut log = AuditLog::open(audit_path(a)).ok();
    // Validate the plan BEFORE anything destructive (including --release, which unmounts / clears the disk).
    if let Err(x) = plan.resolve(dev.size_bytes, os) {
        audit(
            &mut log,
            &dev,
            "format",
            "-",
            "rejected",
            &x.to_string(),
            serde_json::json!({}),
        );
        e(&x.to_string());
    }

    let mut release_needed = false;
    let mut auth = match guard.authorize(&dev, Operation::Format, Caller::Cli, &conf) {
        Ok(x) => x,
        Err(SafetyError::Protected { .. }) if a.flag("--release") && dev.releasable() => {
            release_needed = true;
            guard
                .authorize(&dev.without_mounts(), Operation::Format, Caller::Cli, &conf)
                .unwrap_or_else(|x| e(&x.to_string()))
        }
        Err(x) => {
            audit(
                &mut log,
                &dev,
                "format",
                "-",
                "blocked",
                &x.to_string(),
                serde_json::json!({}),
            );
            e(&x.to_string())
        }
    };
    let mode = mode_str(auth.mode);
    if dev.bus == Bus::Image && auth.mode == Mode::Real {
        e("formatting needs a block device: attach the image first (losetup -P) and pass /dev/loopN");
    }
    if release_needed {
        let r = release_device(&SystemRunner, &auth.clone(), &dev)
            .map_err(|x| x.to_string())
            .unwrap_or_else(|m| e(&m));
        audit(
            &mut log,
            &dev,
            "release",
            "-",
            mode,
            "ok",
            serde_json::json!({ "commands": r }),
        );
        if auth.mode == Mode::Real {
            dev = resolve(&dev_arg).unwrap_or_else(|m| e(&m));
            auth = guard
                .authorize(&dev, Operation::Format, Caller::Cli, &conf)
                .unwrap_or_else(|x| e(&x.to_string()));
        }
    }
    audit(
        &mut log,
        &dev,
        "format",
        "-",
        mode,
        "started",
        serde_json::json!({ "plan": &plan }),
    );

    let dev_for_zero = dev.clone();
    let mut pre_zero = || -> Result<(), String> {
        let wauth = guard
            .authorize(&dev_for_zero, Operation::Wipe, Caller::Cli, &conf)
            .map_err(|x| x.to_string())?;
        let mut t = FileTarget::open(
            Path::new(&wauth.device_path),
            !a.flag("--no-direct"),
            Some(dev_for_zero.size_bytes),
        )
        .map_err(|x| x.to_string())?;
        let mut o = WipeOptions::new(Method::Zero);
        o.verify = VerifyMode::None;
        let r = run_wipe(&mut t, &wauth, &o, &WipeControl::new(), None, &mut |_| {})
            .map_err(|x| x.to_string())?;
        if r.status == Status::Completed {
            Ok(())
        } else {
            Err(format!("zero fill ended as {:?}", r.status))
        }
    };
    match format::apply_then(
        &SystemRunner,
        &auth,
        &dev,
        &plan,
        os,
        true,
        &mut pre_zero,
        &after,
    ) {
        Ok(rep) => {
            audit(
                &mut log,
                &dev,
                "format",
                "-",
                mode,
                if rep.verified || rep.dry_run {
                    "ok"
                } else {
                    "verification-mismatch"
                },
                serde_json::json!({ "mismatches": rep.mismatches }),
            );
            if json {
                println!(
                    "{}",
                    serde_json::json!({ "event": "report", "mode": mode, "report": rep })
                );
            } else {
                for c in &rep.commands {
                    println!("{}{c}", if rep.dry_run { "[dry-run] " } else { "$ " });
                }
                if !rep.dry_run {
                    println!(
                        "{}",
                        if rep.verified {
                            "verified: layout and filesystems match the plan".to_string()
                        } else {
                            format!("MISMATCH: {:?}", rep.mismatches)
                        }
                    );
                    for m in &rep.mounted {
                        println!("mounted: {} -> {}", m.device, m.mountpoint);
                    }
                }
            }
            std::process::exit(if rep.verified || rep.dry_run { 0 } else { 3 });
        }
        Err(x) => {
            audit(
                &mut log,
                &dev,
                "format",
                "-",
                mode,
                "error",
                serde_json::json!({ "error": x.to_string() }),
            );
            e(&x.to_string())
        }
    }
}

fn file_guard(a: &Args) -> Guard {
    let mut cfg = SafetyConfig::from_env();
    cfg.cli_assume_yes = a.flag("--yes");
    Guard::new(cfg)
}

fn main() {
    let cfg = SafetyConfig::from_env();
    let a = Args(std::env::args().skip(1).collect());
    let json = a.flag("--json");
    match a.0.first().map(String::as_str) {
        Some("status") | None => {
            let out = serde_json::json!({
                "version": voidforge_core::VERSION,
                "mode": if cfg.allow_destructive { "real" } else { "dry-run" },
                "env": ENV_ALLOW,
                "test_mode": cfg.test_devices.is_some(),
            });
            println!("{out}");
        }
        Some("methods") => {
            let all = [
                "zero",
                "one",
                "random",
                "dod",
                "dod-ece",
                "schneier",
                "gutmann",
                "hmg-baseline",
                "hmg-enhanced",
                "nist-clear",
                "headers",
            ];
            let v: Vec<_> = all
                .iter()
                .map(|m| {
                    let i = Method::parse(m).expect("known").info();
                    serde_json::json!({ "id": i.id, "passes": i.passes, "ssd_suitable": i.ssd_suitable, "description": i.description })
                })
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&v).expect("serialisable")
            );
        }
        Some("list") => match system_provider().list() {
            Ok(devs) if json => {
                let v: Vec<_> = devs.iter().map(with_protection).collect();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&v).expect("serialisable")
                );
            }
            Ok(devs) => {
                for d in devs {
                    let flag = if d.is_protected() {
                        "PROTECTED"
                    } else {
                        "free"
                    };
                    println!(
                        "{:<8} {:<22} {:>8} MiB  {:<10} {}",
                        d.id,
                        d.path,
                        d.size_bytes >> 20,
                        flag,
                        d.model
                    );
                }
            }
            Err(e) => fail(&e.to_string(), json, 1),
        },
        Some("watch") => {
            let p = system_provider();
            let mut w = Watcher::new(p.as_ref()).unwrap_or_else(|e| fail(&e.to_string(), true, 1));
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                match w.poll() {
                    Ok(evs) => evs.iter().for_each(|e| {
                        println!("{}", serde_json::to_string(e).expect("serialisable"))
                    }),
                    Err(e) => fail(&e.to_string(), true, 1),
                }
            }
        }
        Some("wipe") => cmd_wipe(&a),
        Some("format") => cmd_format(&a),
        Some("recover") | Some("image") => recover_cmd::run(&a.0),
        Some("hw-caps") => {
            let dev = resolve(
                &a.opt("--device")
                    .unwrap_or_else(|| fail("--device is required", json, 1)),
            )
            .unwrap_or_else(|e| fail(&e, json, 1));
            println!(
                "{}",
                serde_json::to_string_pretty(&voidforge_core::wipe::hw::capabilities(&dev))
                    .expect("serialisable")
            );
        }
        Some("health") => {
            let dev = resolve(
                &a.opt("--device")
                    .unwrap_or_else(|| fail("--device is required", json, 1)),
            )
            .unwrap_or_else(|e| fail(&e, json, 1));
            println!(
                "{}",
                serde_json::to_string_pretty(&voidforge_core::health::collect(&dev))
                    .expect("serialisable")
            );
        }
        Some("hw-report") => {
            use voidforge_core::{health, hwreport, profile, wipe::hw as hwm};
            let dev = resolve(
                &a.opt("--device")
                    .unwrap_or_else(|| fail("--device is required", json, 1)),
            )
            .unwrap_or_else(|e| fail(&e, json, 1));
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|t| t.as_secs())
                .unwrap_or(0);
            let rep = hwreport::build(
                &dev,
                &profile::profile(&dev),
                &hwm::capabilities(&dev),
                &health::collect(&dev),
                now,
            );
            let md = hwreport::markdown(&rep);
            if let Some(dir) = a.opt("--out") {
                let dir = std::path::PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap_or_else(|e| fail(&e.to_string(), json, 1));
                let stem = hwreport::stem(&dev);
                std::fs::write(
                    dir.join(format!("{stem}.json")),
                    serde_json::to_vec_pretty(&rep).expect("serialisable"),
                )
                .and_then(|_| std::fs::write(dir.join(format!("{stem}.md")), &md))
                .unwrap_or_else(|e| fail(&e.to_string(), json, 1));
                eprintln!("saved {}/{stem}.{{json,md}}", dir.display());
            }
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&rep).expect("serialisable")
                );
            } else {
                println!("{md}");
            }
        }
        #[cfg(windows)]
        Some("hw-erase") => fail("hw-erase is Linux-only for now", json, 1),
        #[cfg(not(windows))]
        Some("hw-erase") => {
            let dev = resolve(
                &a.opt("--device")
                    .unwrap_or_else(|| fail("--device is required", json, 1)),
            )
            .unwrap_or_else(|e| fail(&e, json, 1));
            let m = match a.opt("--method").unwrap_or_default().as_str() {
                "discard" => HwMethod::Discard,
                "ata" => HwMethod::AtaSecureErase,
                "ata-enhanced" => HwMethod::AtaEnhancedErase,
                "nvme-format" => HwMethod::NvmeFormat,
                "nvme-format-crypto" => HwMethod::NvmeFormatCrypto,
                "nvme-sanitize-block" => HwMethod::NvmeSanitizeBlock,
                "nvme-sanitize-crypto" => HwMethod::NvmeSanitizeCrypto,
                o => fail(&format!("unknown hw method '{o}'"), json, 1),
            };
            let mut cfg = SafetyConfig::from_env();
            cfg.cli_assume_yes = a.flag("--yes");
            let conf = Confirmation {
                acknowledged: a.opt("--confirm").is_some(),
                typed_id: a.opt("--confirm").unwrap_or_default(),
            };
            let auth = Guard::new(cfg)
                .authorize(&dev, Operation::Wipe, Caller::Cli, &conf)
                .unwrap_or_else(|e| fail(&e.to_string(), json, 1));
            let caps = hw::detect_linux(&SystemRunner, &dev, Path::new("/sys/block"));
            let mut log = AuditLog::open(audit_path(&a)).ok();
            let res = hw::run(&SystemRunner, &auth, &dev, m, &caps);
            audit(
                &mut log,
                &dev,
                "hw-erase",
                &format!("{m:?}"),
                mode_str(auth.mode),
                if res.is_ok() { "ok" } else { "error" },
                serde_json::json!({ "detail": format!("{res:?}") }),
            );
            match res {
                Ok(l) => println!(
                    "{}",
                    serde_json::json!({ "mode": mode_str(auth.mode), "commands": l })
                ),
                Err(e) => fail(&e, json, 1),
            }
        }
        Some("shred") => {
            let path = a
                .positional()
                .unwrap_or_else(|| fail("usage: shred <path> [--method M]", json, 1));
            let method = Method::parse(&a.opt("--method").unwrap_or_else(|| "dod".into()))
                .unwrap_or_else(|m| fail(&m, json, 1));
            let auth = file_guard(&a)
                .authorize_path(&path)
                .unwrap_or_else(|e| fail(&e.to_string(), json, 1));
            let mut rep = ShredReport::default();
            shred_path(&auth, &method, &mut rep).unwrap_or_else(|e| fail(&e.to_string(), json, 1));
            println!(
                "{}",
                serde_json::json!({ "mode": mode_str(auth.mode), "report": rep })
            );
        }
        Some("free-space") => {
            let path = a
                .positional()
                .unwrap_or_else(|| fail("usage: free-space <dir> [--method M]", json, 1));
            let method = Method::parse(&a.opt("--method").unwrap_or_else(|| "zero".into()))
                .unwrap_or_else(|m| fail(&m, json, 1));
            let auth = file_guard(&a)
                .authorize_path(&path)
                .unwrap_or_else(|e| fail(&e.to_string(), json, 1));
            let n = wipe_free_space(&auth, &method, &mut |_| {})
                .unwrap_or_else(|e| fail(&e.to_string(), json, 1));
            println!(
                "{}",
                serde_json::json!({ "mode": mode_str(auth.mode), "bytes_written": n })
            );
        }
        Some("cert-verify") => {
            let p = a
                .positional()
                .unwrap_or_else(|| fail("usage: cert-verify <cert.json>", json, 1));
            let c: Certificate = serde_json::from_str(
                &std::fs::read_to_string(&p).unwrap_or_else(|e| fail(&e.to_string(), json, 1)),
            )
            .unwrap_or_else(|e| fail(&e.to_string(), json, 1));
            let key = std::env::var("VOIDFORGE_CERT_KEY").ok();
            let ok = c.verify(key.as_deref().map(str::as_bytes));
            println!("{}", serde_json::json!({ "valid": ok }));
            std::process::exit(if ok { 0 } else { 1 });
        }
        Some(other) => fail(&format!("unknown command: {other}"), json, 2),
    }
}
