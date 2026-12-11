//! Scan orchestration, resumable sessions and the recovery report.
use super::carve::{carve, CarveOptions};
use super::extract::{extract_file, Extracted};
use super::layout::{detect_fs, read_table, scan_lost_partitions, PartInfo};
use super::source::{ReadOnlySource, SubSource};
use super::{ext4, fat, ntfs, FoundFile, RecoverError};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Session {
    pub version: u32,
    pub source: String,
    pub source_size: u64,
    pub quick_done: bool,
    pub partitions: Vec<PartInfo>,
    pub carve_pos: u64,
    pub carve_done: bool,
    pub next_id: u64,
    pub files: Vec<FoundFile>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub quick: bool,
    pub deep: bool,
    pub only_deleted: bool,
    pub only_types: Option<Vec<String>>,
    pub carve_align: u64,
    /// Stop carving at this offset (partial scan; resume later with the same session).
    pub carve_limit: Option<u64>,
}

impl Default for ScanOptions {
    fn default() -> Self {
        ScanOptions {
            quick: true,
            deep: true,
            only_deleted: false,
            only_types: None,
            carve_align: 512,
            carve_limit: None,
        }
    }
}

impl Session {
    pub fn new(source: &str, size: u64) -> Self {
        Session {
            version: 1,
            source: source.into(),
            source_size: size,
            ..Default::default()
        }
    }
    pub fn save(&self, path: &Path) -> Result<(), RecoverError> {
        let tmp = path.with_extension("tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec(self).map_err(|e| RecoverError::Io(e.to_string()))?,
        )?;
        std::fs::rename(&tmp, path)?; // atomic: a crash never leaves half a session
        Ok(())
    }
    pub fn load(path: &Path) -> Result<Self, RecoverError> {
        let s: Session = serde_json::from_slice(&std::fs::read(path)?)
            .map_err(|e| RecoverError::Io(format!("session: {e}")))?;
        if s.version != 1 {
            return Err(RecoverError::Io("unsupported session version".into()));
        }
        Ok(s)
    }
}

fn shift(mut f: FoundFile, base: u64) -> FoundFile {
    for e in f.extents.iter_mut() {
        if e.offset != u64::MAX {
            e.offset += base;
        }
    }
    f
}

fn fs_scan(
    sub: &dyn ReadOnlySource,
    fs: &str,
    only_deleted: bool,
) -> Result<Vec<FoundFile>, RecoverError> {
    match fs {
        "ntfs" => ntfs::scan(sub, only_deleted),
        "fat12" | "fat16" | "fat32" | "exfat" => fat::scan(sub, only_deleted),
        "ext2" | "ext3" | "ext4" => ext4::scan(sub, only_deleted),
        other => Err(RecoverError::Fs(format!(
            "no quick-recovery support for {other} (deep scan still works)"
        ))),
    }
}

/// Phase 1: partitions + filesystem metadata. Phase 2: carving. Both resumable through `sess`.
pub fn run_scan(
    src: &dyn ReadOnlySource,
    sess: &mut Session,
    o: &ScanOptions,
    sess_path: Option<&Path>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str, u64, u64),
) -> Result<(), RecoverError> {
    if sess.source_size != src.size() {
        return Err(RecoverError::Refused(
            "session belongs to a source of a different size".into(),
        ));
    }
    let save = |s: &Session| {
        if let Some(p) = sess_path {
            let _ = s.save(p);
        }
    };
    if o.quick && !sess.quick_done {
        let mut parts = read_table(src);
        if parts.is_empty() {
            if let Some((fs, size)) = detect_fs(src, 0) {
                parts.push(PartInfo {
                    index: 1,
                    start: 0,
                    size: size.max(src.size()).min(src.size()),
                    fs,
                    found_by: "signature".into(),
                });
            } else {
                progress("lost-partitions", 0, src.size());
                parts = scan_lost_partitions(src, cancel, &mut |a, b| {
                    progress("lost-partitions", a, b)
                });
                if !parts.is_empty() {
                    sess.warnings.push(format!(
                        "no partition table: {} partition(s) located by filesystem signature",
                        parts.len()
                    ));
                }
            }
        }
        for p in parts.iter().filter(|p| p.fs != "unknown") {
            let sz = if p.size == 0 {
                src.size() - p.start
            } else {
                p.size.min(src.size() - p.start)
            };
            let sub = SubSource {
                inner: src,
                base: p.start,
                len: sz,
            };
            progress("quick", p.start, src.size());
            match fs_scan(&sub, &p.fs, o.only_deleted) {
                Ok(v) => {
                    for f in v {
                        let mut f = shift(f, p.start);
                        sess.next_id += 1;
                        f.id = sess.next_id;
                        sess.files.push(f);
                    }
                }
                Err(e) => sess
                    .warnings
                    .push(format!("partition {} ({}): {e}", p.index, p.fs)),
            }
        }
        sess.partitions = parts;
        sess.quick_done = true;
        save(sess);
    }
    if o.deep && !sess.carve_done {
        let co = CarveOptions {
            align: o.carve_align,
            start: sess.carve_pos,
            end: o.carve_limit,
            only: o.only_types.clone(),
            min_quality: 0,
        };
        let mut next = sess.next_id;
        let mut found = vec![];
        let r = carve(
            src,
            &co,
            cancel,
            &mut next,
            &mut |a, b| progress("deep", a, b),
            &mut |f| found.push(f),
        )?;
        sess.next_id = next;
        sess.files.extend(found);
        sess.carve_pos = r;
        sess.carve_done = r >= src.size();
        save(sess);
    }
    Ok(())
}

/// Same content (offset+size) seen by quick and deep scan counts once; the quick entry wins (has name/path).
pub fn dedup(files: &mut Vec<FoundFile>) {
    use std::collections::HashSet;
    let key = |f: &FoundFile| f.extents.first().map(|e| (e.offset, f.size));
    // A deep-scan file reassembled from several pieces beats a deleted FAT/exFAT entry that only
    // *assumed* contiguous clusters at the same place.
    let reassembled: HashSet<(u64, u64)> = files
        .iter()
        .filter(|f| f.origin == super::Origin::Carve && f.is_fragmented())
        .filter_map(key)
        .collect();
    files.retain(|f| {
        !(f.origin != super::Origin::Carve
            && f.deleted
            && !f.is_fragmented()
            && key(f).is_some_and(|k| reassembled.contains(&k)))
    });
    let quick_keys: HashSet<(u64, u64)> = files
        .iter()
        .filter(|f| f.origin != super::Origin::Carve)
        .filter_map(key)
        .collect();
    files.retain(|f| {
        f.origin != super::Origin::Carve || key(f).is_none_or(|k| !quick_keys.contains(&k))
    });
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub source: String,
    pub source_sha256_before: Option<String>,
    pub source_sha256_after: Option<String>,
    pub source_unchanged: Option<bool>,
    pub destination: String,
    pub recovered: Vec<ReportEntry>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ReportEntry {
    pub file: FoundFile,
    pub output: Option<Extracted>,
    pub error: Option<String>,
}

pub fn recover_files(
    src: &dyn ReadOnlySource,
    files: &[FoundFile],
    dest: &Path,
    keep_paths: bool,
) -> Vec<ReportEntry> {
    std::fs::create_dir_all(dest).ok();
    files
        .iter()
        .map(|f| match extract_file(src, f, dest, keep_paths) {
            Ok(x) => ReportEntry {
                file: f.clone(),
                output: Some(x),
                error: None,
            },
            Err(e) => ReportEntry {
                file: f.clone(),
                output: None,
                error: Some(e.to_string()),
            },
        })
        .collect()
}

pub fn honesty_notes(sess: &Session) -> Vec<String> {
    let mut n = vec![
        "Recovery only finds data that is still physically on the disk. Overwritten, zero-filled or securely erased data cannot be recovered.".to_string(),
        "On SSDs with TRIM the controller may have discarded deleted blocks; results can be empty even right after deleting.".to_string(),
    ];
    if sess.files.is_empty() {
        n.push("Nothing was found: the disk may be blank, securely wiped, or use an unsupported layout.".into());
    }
    n
}

pub fn out_dir_for(base: &Path, sess: &Session) -> PathBuf {
    base.join(format!(
        "recovered-{}",
        sess.source.rsplit('/').next().unwrap_or("source")
    ))
}
