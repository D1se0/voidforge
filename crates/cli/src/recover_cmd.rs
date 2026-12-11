//! `voidforge recover ...` and `voidforge image`: strictly read-only on the source.
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use voidforge_core::platform::system_provider;
use voidforge_core::recover::image::{create_image, hash_source};
use voidforge_core::recover::layout::{read_table, scan_lost_partitions};
use voidforge_core::recover::session::{
    dedup, honesty_notes, recover_files, run_scan, Report, ScanOptions, Session,
};
use voidforge_core::recover::sig;
use voidforge_core::recover::source::{check_destination, FileSource, ReadOnlySource};

fn opt(a: &[String], n: &str) -> Option<String> {
    a.iter()
        .position(|x| x == n)
        .and_then(|i| a.get(i + 1))
        .cloned()
}
fn flag(a: &[String], n: &str) -> bool {
    a.iter().any(|x| x == n)
}
fn die(m: &str) -> ! {
    eprintln!("error: {m}");
    std::process::exit(1)
}

fn mounts_of(path: &Path) -> Vec<String> {
    let want = Some(
        path.canonicalize()
            .unwrap_or_else(|_| path.to_path_buf())
            .to_string_lossy()
            .into_owned(),
    );
    let Ok(devs) = system_provider().list() else {
        return vec![];
    };
    devs.iter()
        .filter(|d| Some(&d.path) == want.as_ref())
        .flat_map(|d| d.partitions.iter().flat_map(|p| p.mountpoints.clone()))
        .collect()
}

fn open_source(a: &[String]) -> FileSource {
    let s = opt(a, "--source").unwrap_or_else(|| die("--source is required"));
    // `--size N` limits the examined area to the first N bytes (read-only either way).
    // Raw Windows devices cannot be sized with seek(): take the size from device enumeration.
    let size: Option<u64> = opt(a, "--size").and_then(|v| v.parse().ok());
    #[cfg(windows)]
    let size = size.or_else(|| {
        system_provider()
            .list()
            .ok()?
            .into_iter()
            .find(|d| d.path.eq_ignore_ascii_case(&s))
            .map(|d| d.size_bytes)
    });
    FileSource::open(Path::new(&s), size)
        .unwrap_or_else(|e| die(&format!("cannot open {s} read-only: {e}")))
}

pub fn run(args: &[String]) {
    let (cmd, a) = (args[0].as_str(), &args[1..]);
    let sub = if cmd == "image" {
        "image"
    } else {
        a.first().map(String::as_str).unwrap_or("")
    };
    let a: &[String] = if cmd == "image" {
        a
    } else {
        &a[a.len().min(1)..]
    };
    let json = flag(a, "--json");
    match sub {
        "image" => {
            let src = open_source(a);
            let dest = PathBuf::from(opt(a, "--dest").unwrap_or_else(|| die("--dest is required")));
            let dir = dest
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            check_destination(&src.path, dir, &mounts_of(&src.path))
                .unwrap_or_else(|e| die(&e.to_string()));
            let cancel = AtomicBool::new(false);
            let mut last = 0;
            let r = create_image(&src, &dest, 4 << 20, &cancel, &mut |d, t| {
                if !json && d * 100 / t.max(1) != last {
                    last = d * 100 / t.max(1);
                    eprint!("\rimaging {last}%");
                }
            })
            .unwrap_or_else(|e| die(&e.to_string()));
            println!("{}", serde_json::to_string(&r).expect("serialisable"));
        }
        "partitions" => {
            let src = open_source(a);
            let mut p = read_table(&src);
            if p.is_empty() || flag(a, "--deep") {
                p = scan_lost_partitions(&src, &AtomicBool::new(false), &mut |_, _| {});
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&p).expect("serialisable")
            );
        }
        "types" => {
            for t in sig::all_types() {
                println!("{t}");
            }
        }
        "scan" => {
            let src = open_source(a);
            let sess_path =
                PathBuf::from(opt(a, "--session").unwrap_or_else(|| die("--session is required")));
            let mut sess = if sess_path.exists() && !flag(a, "--fresh") {
                Session::load(&sess_path).unwrap_or_else(|e| die(&e.to_string()))
            } else {
                Session::new(&src.path.to_string_lossy(), src.size())
            };
            let o = ScanOptions {
                quick: !flag(a, "--no-quick"),
                deep: !flag(a, "--no-deep"),
                only_deleted: flag(a, "--only-deleted"),
                only_types: opt(a, "--types").map(|t| t.split(',').map(str::to_string).collect()),
                carve_align: opt(a, "--align")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(512),
                carve_limit: opt(a, "--stop-at").and_then(|v| v.parse().ok()),
            };
            let cancel = AtomicBool::new(false);
            run_scan(
                &src,
                &mut sess,
                &o,
                Some(&sess_path),
                &cancel,
                &mut |_, _, _| {},
            )
            .unwrap_or_else(|e| die(&e.to_string()));
            dedup(&mut sess.files);
            sess.save(&sess_path)
                .unwrap_or_else(|e| die(&e.to_string()));
            let out = serde_json::json!({
                "files": sess.files.len(),
                "deleted": sess.files.iter().filter(|f| f.deleted).count(),
                "carved": sess.files.iter().filter(|f| f.origin == voidforge_core::recover::Origin::Carve).count(),
                "carve_pos": sess.carve_pos, "carve_done": sess.carve_done,
                "partitions": sess.partitions, "warnings": sess.warnings, "notes": honesty_notes(&sess),
            });
            println!(
                "{}",
                if json {
                    out.to_string()
                } else {
                    serde_json::to_string_pretty(&out).expect("serialisable")
                }
            );
        }
        "list" => {
            let sess = Session::load(Path::new(
                &opt(a, "--session").unwrap_or_else(|| die("--session is required")),
            ))
            .unwrap_or_else(|e| die(&e.to_string()));
            if json {
                println!(
                    "{}",
                    serde_json::to_string(&sess.files).expect("serialisable")
                );
            } else {
                for f in &sess.files {
                    println!(
                        "{:>6} {:<6} {:>3}% {:>10} {} {}{}",
                        f.id,
                        format!("{:?}", f.origin).to_lowercase(),
                        f.quality,
                        f.size,
                        if f.deleted { "DEL" } else { "   " },
                        if f.path.is_empty() { &f.name } else { &f.path },
                        if f.is_fragmented() {
                            "  [fragmented]"
                        } else {
                            ""
                        }
                    );
                }
            }
        }
        "extract" => {
            let src = open_source(a);
            let sess = Session::load(Path::new(
                &opt(a, "--session").unwrap_or_else(|| die("--session is required")),
            ))
            .unwrap_or_else(|e| die(&e.to_string()));
            let dest = PathBuf::from(opt(a, "--dest").unwrap_or_else(|| die("--dest is required")));
            // check BEFORE creating anything: a refused destination must leave no trace on the source
            check_destination(&src.path, &dest, &mounts_of(&src.path))
                .unwrap_or_else(|e| die(&e.to_string()));
            std::fs::create_dir_all(&dest).unwrap_or_else(|e| die(&e.to_string()));
            let minq: u8 = opt(a, "--min-quality")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let ids: Option<Vec<u64>> =
                opt(a, "--ids").map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect());
            let sel: Vec<_> = sess
                .files
                .iter()
                .filter(|f| {
                    f.quality >= minq
                        && ids.as_ref().is_none_or(|l| l.contains(&f.id))
                        && (!flag(a, "--only-deleted") || f.deleted)
                })
                .cloned()
                .collect();
            let verify = flag(a, "--verify-source");
            let before = verify.then(|| hash_source(&src).unwrap_or_else(|e| die(&e.to_string())));
            let rec = recover_files(&src, &sel, &dest, flag(a, "--keep-paths"));
            let after = verify.then(|| hash_source(&src).unwrap_or_else(|e| die(&e.to_string())));
            let report = Report {
                source: sess.source.clone(),
                source_unchanged: before.as_ref().zip(after.as_ref()).map(|(x, y)| x == y),
                source_sha256_before: before,
                source_sha256_after: after,
                destination: dest.to_string_lossy().into_owned(),
                recovered: rec,
                warnings: sess.warnings.clone(),
            };
            let text = serde_json::to_string_pretty(&report).expect("serialisable");
            if let Some(p) = opt(a, "--report") {
                std::fs::write(p, &text).unwrap_or_else(|e| die(&e.to_string()));
            }
            let ok = report
                .recovered
                .iter()
                .filter(|r| r.output.is_some())
                .count();
            println!(
                "{}",
                serde_json::json!({ "extracted": ok, "failed": report.recovered.len() - ok, "source_unchanged": report.source_unchanged })
            );
            if report.source_unchanged == Some(false) {
                std::process::exit(5);
            }
        }
        _ => die(
            "usage: recover scan|list|extract|partitions|types  |  image --source S --dest FILE",
        ),
    }
}
