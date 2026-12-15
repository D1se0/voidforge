use crate::paths::give_to_user;
use crate::server::{fail, send, Fail, JobRec, Out, Shared};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use voidforge_core::device::DeviceInfo;
use voidforge_core::format;
use voidforge_core::ipc::protocol::{parse_method, parse_verify, Action, Source};
use voidforge_core::platform::release_device;
use voidforge_core::recover::image::{create_image, hash_source};
use voidforge_core::recover::session::{
    dedup, honesty_notes, recover_files, run_scan, ScanOptions, Session,
};
use voidforge_core::recover::source::{check_destination, FileSource, ReadOnlySource};
use voidforge_core::safety::{Authorization, Caller, Confirmation, Mode, Operation};
use voidforge_core::wipe::cert::Certificate;
use voidforge_core::wipe::engine::{run_wipe, Progress, Status, WipeControl, WipeOptions};
use voidforge_core::wipe::{FileTarget, Method, NullTarget, Target};

pub fn mode_str(m: Mode) -> &'static str {
    match m {
        Mode::DryRun => "dry-run",
        Mode::Real => "real",
        Mode::ReadOnly => "read-only",
    }
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn new_job(sh: &Arc<Shared>, kind: &str, device: Option<&str>) -> Result<u64, Fail> {
    {
        let jobs = sh.jobs.lock().unwrap();
        if jobs.values().filter(|j| j.status == "running").count() >= sh.cfg.max_jobs {
            return fail("busy", "too many running jobs");
        }
    }
    if let Some(d) = device {
        sh.lock_device(d)?;
    }
    let id = sh.next_job_id();
    sh.jobs.lock().unwrap().insert(
        id,
        JobRec {
            id,
            kind: kind.into(),
            device_id: device.map(String::from),
            status: "running".into(),
            started_unix: now_unix(),
            result: None,
            ctrl: WipeControl::new(),
            cancel: Arc::new(AtomicBool::new(false)),
        },
    );
    Ok(id)
}

pub(crate) fn handles(sh: &Arc<Shared>, job: u64) -> (WipeControl, Arc<AtomicBool>) {
    let j = sh.jobs.lock().unwrap();
    let r = &j[&job];
    (r.ctrl.clone(), r.cancel.clone())
}

fn finish(sh: &Arc<Shared>, out: &Out, job: u64, status: &str, result: serde_json::Value) {
    let dev = {
        let mut j = sh.jobs.lock().unwrap();
        let r = j.get_mut(&job).expect("job exists");
        r.status = status.into();
        r.result = Some(result.clone());
        r.device_id.clone()
    };
    if let Some(d) = dev {
        sh.unlock_device(&d);
    }
    send(
        out,
        &json!({ "event": "job_done", "job": job, "status": status, "result": result }).to_string(),
    );
}

/// Wipe / format after the two-step confirmation. Every outcome is audited.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_destructive(
    sh: Arc<Shared>,
    out: Out,
    job: u64,
    action: Action,
    dev: DeviceInfo,
    auth: Authorization,
    conf: Confirmation,
    release_needed: bool,
    ctrl: WipeControl,
    _cancel: Arc<AtomicBool>,
) {
    let r = match &action {
        Action::Wipe { .. } => wipe(
            &sh,
            &out,
            job,
            &action,
            dev.clone(),
            auth,
            &conf,
            release_needed,
            &ctrl,
        ),
        Action::Format { .. } => {
            format_job(&sh, job, &action, dev.clone(), auth, &conf, release_needed)
        }
    };
    let (status, result) = match r {
        Ok(x) => x,
        Err(e) => {
            sh.audit(
                Some(&dev),
                "job",
                "-",
                "-",
                "error",
                json!({ "job": job, "error": e }),
            );
            ("failed".to_string(), json!({ "error": e }))
        }
    };
    finish(&sh, &out, job, &status, result);
}

#[allow(clippy::too_many_arguments)]
fn wipe(
    sh: &Arc<Shared>,
    out: &Out,
    job: u64,
    action: &Action,
    mut dev: DeviceInfo,
    mut auth: Authorization,
    conf: &Confirmation,
    release_needed: bool,
    ctrl: &WipeControl,
) -> Result<(String, serde_json::Value), String> {
    let Action::Wipe {
        method,
        verify,
        block_size,
        cert_dir,
        ..
    } = action
    else {
        return Err("not a wipe".into());
    };
    let m: Method = parse_method(method).map_err(|e| e.to_string())?;
    let mut opts = WipeOptions::new(m);
    opts.verify = parse_verify(verify).map_err(|e| e.to_string())?;
    if let Some(b) = block_size {
        opts.block_size = *b as usize;
    }
    let g = sh.guard();
    if release_needed {
        let r = release_device(&*sh.svc.runner, &auth, &dev).map_err(|e| e.to_string())?;
        sh.audit(
            Some(&dev),
            "release",
            "-",
            mode_str(auth.mode),
            "ok",
            json!({ "commands": r, "job": job }),
        );
        if auth.mode == Mode::Real {
            // list again and authorise strictly: now nothing may protect the device
            dev = sh.device(&dev.id).map_err(|f| f.msg)?;
            auth = g
                .authorize(&dev, Operation::Wipe, Caller::Gui, conf)
                .map_err(|e| e.to_string())?;
        }
    }
    let mode = mode_str(auth.mode);
    sh.audit(
        Some(&dev),
        "wipe",
        opts.method.info().id,
        mode,
        "started",
        json!({ "job": job, "verify": verify, "block_size": opts.block_size, "via": "helper" }),
    );
    opts.checkpoint = (auth.mode == Mode::Real).then(|| {
        sh.cfg.checkpoint_dir.join(format!(
            "{}-{job}.checkpoint.json",
            dev.id.to_ascii_lowercase()
        ))
    });
    let mut target: Box<dyn Target> = if auth.mode == Mode::Real {
        Box::new(
            FileTarget::open(
                Path::new(&auth.device_path),
                sh.cfg.direct_io,
                Some(dev.size_bytes),
            )
            .map_err(|e| format!("cannot open {}: {e}", auth.device_path))?,
        )
    } else {
        Box::new(NullTarget(dev.size_bytes))
    };
    let mut last = Instant::now() - std::time::Duration::from_secs(1);
    let o2 = out.clone();
    let mut cb = |p: &Progress| {
        if last.elapsed().as_millis() >= 250 || p.overall_percent >= 100.0 {
            last = Instant::now();
            send(
                &o2,
                &json!({ "event": "progress", "job": job, "data": p }).to_string(),
            );
        }
    };
    let report =
        run_wipe(target.as_mut(), &auth, &opts, ctrl, None, &mut cb).map_err(|e| e.to_string())?;
    sh.audit(Some(&dev), "wipe", &report.method, mode, &format!("{:?}", report.status), json!({ "job": job, "bytes_written": report.bytes_written, "verification_ok": report.verification.ok, "sha256": report.verification.final_sha256, "failed_blocks": report.failed_blocks.len() }));
    let cert = Certificate::new(&dev, &report, sh.cfg.cert_key.as_deref());
    let mut cert_path = None;
    if let Some(d) = cert_dir {
        let dir = sh.out_path(d).map_err(|f| f.msg)?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let p = dir.join(format!(
            "voidforge-cert-{}-{job}.json",
            dev.id.to_ascii_lowercase()
        ));
        std::fs::write(
            &p,
            serde_json::to_string_pretty(&cert).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        std::fs::write(p.with_extension("pdf"), cert.to_pdf()).map_err(|e| e.to_string())?;
        give_to_user(&dir, sh.cfg.user_uid, sh.cfg.user_gid);
        cert_path = Some(p.to_string_lossy().into_owned());
    }
    let status = match report.status {
        Status::Completed | Status::DryRun => "completed",
        Status::CompletedWithErrors => "completed_with_errors",
        Status::Cancelled => "cancelled",
        Status::Aborted(_) => "failed",
    };
    Ok((
        status.into(),
        json!({ "report": report, "certificate": cert_path }),
    ))
}

fn format_job(
    sh: &Arc<Shared>,
    job: u64,
    action: &Action,
    mut dev: DeviceInfo,
    mut auth: Authorization,
    conf: &Confirmation,
    release_needed: bool,
) -> Result<(String, serde_json::Value), String> {
    let plan = sh.build_plan(action).map_err(|f| f.msg)?;
    plan.resolve(dev.size_bytes, sh.svc.os)
        .map_err(|e| e.to_string())?; // validated before anything destructive, release included
    let g = sh.guard();
    if release_needed {
        let r = release_device(&*sh.svc.runner, &auth, &dev).map_err(|e| e.to_string())?;
        sh.audit(
            Some(&dev),
            "release",
            "-",
            mode_str(auth.mode),
            "ok",
            json!({ "commands": r, "job": job }),
        );
        if auth.mode == Mode::Real {
            dev = sh.device(&dev.id).map_err(|f| f.msg)?;
            auth = g
                .authorize(&dev, Operation::Format, Caller::Gui, conf)
                .map_err(|e| e.to_string())?;
        }
    }
    let mode = mode_str(auth.mode);
    sh.audit(
        Some(&dev),
        "format",
        "-",
        mode,
        "started",
        json!({ "job": job, "plan": &plan, "via": "helper" }),
    );
    let dz = dev.clone();
    let (direct, g2) = (sh.cfg.direct_io, sh.guard());
    let mut pre_zero = || -> Result<(), String> {
        let wauth = g2
            .authorize(&dz, Operation::Wipe, Caller::Gui, conf)
            .map_err(|e| e.to_string())?;
        let mut t = FileTarget::open(Path::new(&wauth.device_path), direct, Some(dz.size_bytes))
            .map_err(|e| e.to_string())?;
        let mut o = WipeOptions::new(Method::Zero);
        o.verify = voidforge_core::wipe::engine::VerifyMode::None;
        let r = run_wipe(&mut t, &wauth, &o, &WipeControl::new(), None, &mut |_| {})
            .map_err(|e| e.to_string())?;
        if r.status == Status::Completed {
            Ok(())
        } else {
            Err(format!("zero fill ended as {:?}", r.status))
        }
    };
    let after = if matches!(action, Action::Format { mount: true, .. }) {
        let uid = sh.cfg.user_uid.unwrap_or(0);
        format::AfterFormat::Mount(format::MountAs {
            uid,
            gid: sh.cfg.user_gid.unwrap_or(uid),
            user: crate::paths::user_name(uid),
        })
    } else {
        format::AfterFormat::KeepUnmounted
    };
    match format::apply_then(
        &*sh.svc.runner,
        &auth,
        &dev,
        &plan,
        sh.svc.os,
        true,
        &mut pre_zero,
        &after,
    ) {
        Ok(rep) => {
            let ok = rep.verified || rep.dry_run;
            sh.audit(
                Some(&dev),
                "format",
                "-",
                mode,
                if ok { "ok" } else { "verification-mismatch" },
                json!({ "job": job, "mismatches": rep.mismatches }),
            );
            Ok((
                if ok {
                    "completed"
                } else {
                    "completed_with_errors"
                }
                .into(),
                json!({ "report": rep }),
            ))
        }
        Err(e) => Err(e.to_string()),
    }
}

// ---------------------------------------------------------------- read-only jobs (recovery, imaging)

pub(crate) enum ReadOnlyJob {
    Image {
        source: Source,
        dest: String,
    },
    Scan {
        source: Source,
        session: String,
        quick: bool,
        deep: bool,
        only_deleted: bool,
        types: Option<Vec<String>>,
    },
    Extract {
        source: Source,
        session: String,
        dest: String,
        ids: Option<Vec<u64>>,
        min_quality: u8,
        keep_paths: bool,
        verify_source: bool,
    },
    Inspect {
        source: Source,
        cells: u32,
        hash: bool,
    },
}

pub(crate) fn start_readonly(
    sh: &Arc<Shared>,
    out: &Out,
    j: ReadOnlyJob,
) -> Result<serde_json::Value, Fail> {
    // everything that can be refused is refused here, synchronously, before a job exists
    let (kind, source, dest_check): (&str, &Source, Option<PathBuf>) = match &j {
        ReadOnlyJob::Image { source, dest } => ("image", source, Some(sh.out_path(dest)?)),
        ReadOnlyJob::Scan {
            source, session, ..
        } => {
            sh.out_path(session)?;
            ("recover_scan", source, None)
        }
        ReadOnlyJob::Extract {
            source,
            session,
            dest,
            ..
        } => {
            sh.out_path(session)?;
            ("recover_extract", source, Some(sh.out_path(dest)?))
        }
        ReadOnlyJob::Inspect { source, .. } => ("inspect", source, None),
    };
    let (path, size, mounts, dev_id) = sh.source_device(source)?;
    if let Some(d) = &dest_check {
        let dir = if matches!(j, ReadOnlyJob::Image { .. }) {
            d.parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| d.clone())
        } else {
            d.clone()
        };
        check_destination(&path, &dir, &mounts).map_err(|e| Fail {
            code: "forbidden",
            msg: e.to_string(),
        })?;
    }
    let job = new_job(sh, kind, None)?;
    sh.audit(None, kind, "-", "read-only", "started", json!({ "job": job, "source": dev_id.clone().unwrap_or_else(|| path.to_string_lossy().into_owned()) }));
    let (_ctrl, cancel) = handles(sh, job);
    let (sh2, out2) = (sh.clone(), out.clone());
    std::thread::spawn(move || {
        let r = run_readonly(&sh2, &out2, job, j, &path, size, &cancel);
        let (status, result) = match r {
            Ok(x) => x,
            Err(e) => ("failed".into(), json!({ "error": e })),
        };
        sh2.audit(None, kind, "-", "read-only", &status, json!({ "job": job }));
        finish(&sh2, &out2, job, &status, result);
    });
    Ok(json!({ "job_id": job }))
}

fn run_readonly(
    sh: &Arc<Shared>,
    out: &Out,
    job: u64,
    j: ReadOnlyJob,
    path: &Path,
    size: Option<u64>,
    cancel: &AtomicBool,
) -> Result<(String, serde_json::Value), String> {
    let src =
        FileSource::open(path, size).map_err(|e| format!("cannot open source read-only: {e}"))?;
    let mut last = Instant::now() - std::time::Duration::from_secs(1);
    let mut prog = |phase: &str, a: u64, b: u64| {
        if last.elapsed().as_millis() >= 250 {
            last = Instant::now();
            send(out, &json!({ "event": "progress", "job": job, "data": { "phase": phase, "done": a, "total": b } }).to_string());
        }
    };
    match j {
        ReadOnlyJob::Inspect { cells, hash, .. } => {
            let mut pending = String::new();
            let mut from = 0usize;
            let mut sent = Instant::now() - std::time::Duration::from_secs(1);
            let rep = voidforge_core::inspect::inspect(
                &src,
                cells as usize,
                hash,
                cancel,
                &mut |done, total, idx, class| {
                    pending.push(class);
                    if sent.elapsed().as_millis() >= 120 || done == total {
                        sent = Instant::now();
                        send(out, &json!({ "event": "progress", "job": job, "data": { "phase": "inspect", "done": done, "total": total, "overall_percent": done as f64 * 100.0 / total.max(1) as f64, "cells_from": from, "cells": pending } }).to_string());
                        from = idx + 1;
                        pending.clear();
                    }
                },
            );
            let status = if rep.cancelled {
                "cancelled"
            } else {
                "completed"
            };
            Ok((status.into(), json!({ "report": rep })))
        }
        ReadOnlyJob::Image { dest, .. } => {
            let d = sh.out_path(&dest).map_err(|f| f.msg)?;
            let rep = create_image(&src, &d, 4 << 20, cancel, &mut |a, b| prog("imaging", a, b))
                .map_err(|e| e.to_string())?;
            give_to_user(&d, sh.cfg.user_uid, sh.cfg.user_gid);
            Ok(("completed".into(), json!({ "image": d, "report": rep })))
        }
        ReadOnlyJob::Scan {
            session,
            quick,
            deep,
            only_deleted,
            types,
            ..
        } => {
            let sp = sh.out_path(&session).map_err(|f| f.msg)?;
            if let Some(p) = sp.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut sess = if sp.exists() {
                Session::load(&sp).map_err(|e| e.to_string())?
            } else {
                Session::new(&path.to_string_lossy(), src.size())
            };
            let o = ScanOptions {
                quick,
                deep,
                only_deleted,
                only_types: types,
                carve_align: 512,
                carve_limit: None,
            };
            run_scan(&src, &mut sess, &o, Some(&sp), cancel, &mut |p, a, b| {
                prog(p, a, b)
            })
            .map_err(|e| e.to_string())?;
            dedup(&mut sess.files);
            sess.save(&sp).map_err(|e| e.to_string())?;
            give_to_user(&sp, sh.cfg.user_uid, sh.cfg.user_gid);
            let cancelled = cancel.load(Ordering::SeqCst);
            Ok((
                if cancelled { "cancelled" } else { "completed" }.into(),
                json!({ "files": sess.files.len(), "deleted": sess.files.iter().filter(|f| f.deleted).count(), "carved": sess.files.iter().filter(|f| f.origin == voidforge_core::recover::Origin::Carve).count(), "partitions": sess.partitions, "warnings": sess.warnings, "notes": honesty_notes(&sess), "carve_done": sess.carve_done }),
            ))
        }
        ReadOnlyJob::Extract {
            session,
            dest,
            ids,
            min_quality,
            keep_paths,
            verify_source,
            ..
        } => {
            let sp = sh.out_path(&session).map_err(|f| f.msg)?;
            let d = sh.out_path(&dest).map_err(|f| f.msg)?;
            let sess = Session::load(&sp).map_err(|e| e.to_string())?;
            std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            let sel: Vec<_> = sess
                .files
                .iter()
                .filter(|f| {
                    f.quality >= min_quality && ids.as_ref().is_none_or(|l| l.contains(&f.id))
                })
                .cloned()
                .collect();
            let before = if verify_source {
                Some(hash_source(&src).map_err(|e| e.to_string())?)
            } else {
                None
            };
            let mut rec = Vec::with_capacity(sel.len());
            let total_bytes: u64 = sel.iter().map(|f| f.size).sum::<u64>().max(1);
            let mut done_bytes = 0u64;
            for (i, f) in sel.iter().enumerate() {
                if cancel.load(Ordering::SeqCst) {
                    break;
                }
                rec.extend(recover_files(&src, std::slice::from_ref(f), &d, keep_paths));
                done_bytes += f.size;
                send(out, &json!({ "event": "progress", "job": job, "data": { "phase": "extract", "overall_percent": done_bytes as f64 * 100.0 / total_bytes as f64, "files_done": i + 1, "files_total": sel.len(), "current": f.name, "ok": rec.last().is_some_and(|r| r.output.is_some()) } }).to_string());
            }
            let after = if verify_source {
                Some(hash_source(&src).map_err(|e| e.to_string())?)
            } else {
                None
            };
            give_to_user(&d, sh.cfg.user_uid, sh.cfg.user_gid);
            let ok = rec.iter().filter(|r| r.output.is_some()).count();
            let unchanged = before.as_ref().zip(after.as_ref()).map(|(a, b)| a == b);
            let status = if unchanged == Some(false) {
                "failed"
            } else {
                "completed"
            };
            Ok((
                status.into(),
                json!({ "extracted": ok, "failed": rec.len() - ok, "source_unchanged": unchanged, "source_sha256": after, "destination": d }),
            ))
        }
    }
}

pub(crate) fn recover_list(sh: &Arc<Shared>, session: &str) -> Result<serde_json::Value, Fail> {
    let sp = sh.out_path(session)?;
    let sess = Session::load(&sp).map_err(|e| Fail {
        code: "not_found",
        msg: e.to_string(),
    })?;
    let files: Vec<_> = sess
        .files
        .iter()
        .take(50_000)
        .map(|f| {
            let mut v = serde_json::to_value(f).unwrap_or_default();
            if let Some(o) = v.as_object_mut() {
                o.remove("inline_data");
            }
            v
        })
        .collect();
    Ok(
        json!({ "files": files, "total": sess.files.len(), "partitions": sess.partitions, "warnings": sess.warnings }),
    )
}

/// First `max_bytes` of one found file, base64 encoded (for previews). Read-only; size-capped.
pub(crate) fn recover_preview(
    sh: &Arc<Shared>,
    source: &Source,
    session: &str,
    id: u64,
    max_bytes: u32,
) -> Result<serde_json::Value, Fail> {
    let sp = sh.out_path(session)?;
    let sess = Session::load(&sp).map_err(|e| Fail {
        code: "not_found",
        msg: e.to_string(),
    })?;
    let Some(f) = sess.files.iter().find(|f| f.id == id) else {
        return fail("not_found", "no such file in the session");
    };
    let (path, size, _, _) = sh.source_device(source)?;
    let src = FileSource::open(&path, size).map_err(|e| Fail {
        code: "internal",
        msg: format!("cannot open source read-only: {e}"),
    })?;
    let data = voidforge_core::recover::extract::read_prefix(&src, f, max_bytes as usize);
    Ok(
        json!({ "id": id, "name": f.name, "kind": f.kind, "size": f.size, "bytes": data.len(), "truncated": (data.len() as u64) < f.size, "base64": b64(&data) }),
    )
}

fn b64(d: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(d.len().div_ceil(3) * 4);
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        o.push(T[(n >> 18) as usize & 63] as char);
        o.push(T[(n >> 12) as usize & 63] as char);
        o.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        o.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    o
}

#[cfg(test)]
mod b64_tests {
    #[test]
    fn matches_rfc4648_vectors() {
        for (i, e) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(super::b64(i.as_bytes()), e);
        }
    }
}
