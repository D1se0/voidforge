#[cfg(unix)]
use proptest::prelude::*;
use sha2::{Digest, Sha256};
use std::sync::atomic::AtomicBool;
use voidforge_core::recover::carve::{carve, CarveOptions};
use voidforge_core::recover::extract::{extract_file, safe_name};
use voidforge_core::recover::image::create_image;
#[cfg(unix)]
use voidforge_core::recover::image::hash_source;
#[cfg(unix)]
use voidforge_core::recover::session::recover_files;
use voidforge_core::recover::session::{dedup, run_scan, ScanOptions, Session};
use voidforge_core::recover::sig::{all_types, SIGS};
use voidforge_core::recover::source::{check_destination, FileSource, MemSource, ReadOnlySource};
use voidforge_core::recover::{Extent, FoundFile, Origin};

fn crc(d: &[u8]) -> u32 {
    let mut c = flate2::Crc::new();
    c.update(d);
    c.sum()
}
fn sha(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}
fn rnd(seed: u64, n: usize) -> Vec<u8> {
    let mut x = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}
fn png(n: usize) -> Vec<u8> {
    let ch = |t: &[u8], d: &[u8]| {
        let mut v = (d.len() as u32).to_be_bytes().to_vec();
        v.extend(t);
        v.extend(d);
        let mut c = t.to_vec();
        c.extend(d);
        v.extend(crc(&c).to_be_bytes());
        v
    };
    let mut ihdr = vec![0, 0, 0, 8, 0, 0, 0, 8, 8, 2, 0, 0, 0];
    ihdr[3] = 8;
    let mut f = b"\x89PNG\r\n\x1a\n".to_vec();
    f.extend(ch(b"IHDR", &ihdr));
    f.extend(ch(b"IDAT", &rnd(7, n)));
    f.extend(ch(b"IEND", b""));
    f
}
fn jpeg(n: usize) -> Vec<u8> {
    let mut f = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16];
    f.extend(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    f.extend([
        0xFF, 0xC0, 0, 17, 8, 0, 64, 0, 64, 3, 1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1,
    ]);
    f.extend([0xFF, 0xDA, 0, 12, 3, 1, 0, 2, 0x11, 3, 0x11, 0, 0x3F, 0]);
    for b in rnd(3, n) {
        f.push(b);
        if b == 0xFF {
            f.push(0);
        }
    }
    f.extend([0xFF, 0xD9]);
    f
}
fn pdf() -> Vec<u8> {
    let mut f = b"%PDF-1.4\n1 0 obj<</Type/Catalog>>endobj\n".to_vec();
    f.extend(vec![b'x'; 300]);
    f.extend(b"\ntrailer<<>>\nstartxref\n0\n%%EOF\n");
    f
}
fn gif() -> Vec<u8> {
    let mut f = b"GIF89a".to_vec();
    f.extend([4, 0, 4, 0, 0, 0, 0]);
    f.extend([0x2C, 0, 0, 0, 0, 4, 0, 4, 0, 0, 2, 2, 0x44, 0x01, 0]);
    f.push(0x3B);
    f
}
fn zip(names: &[&str]) -> Vec<u8> {
    let (mut out, mut cd) = (vec![], vec![]);
    for n in names {
        let off = out.len() as u32;
        let data = b"hello";
        out.extend([b'P', b'K', 3, 4, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend(crc(data).to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend((n.len() as u16).to_le_bytes());
        out.extend([0, 0]);
        out.extend(n.as_bytes());
        out.extend(data);
        cd.extend([b'P', b'K', 1, 2, 20, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        cd.extend(crc(data).to_le_bytes());
        cd.extend((data.len() as u32).to_le_bytes());
        cd.extend((data.len() as u32).to_le_bytes());
        cd.extend((n.len() as u16).to_le_bytes());
        cd.extend([0u8; 12]);
        cd.extend(off.to_le_bytes());
        cd.extend(n.as_bytes());
    }
    let cd_off = out.len() as u32;
    out.extend(&cd);
    out.extend([b'P', b'K', 5, 6, 0, 0, 0, 0]);
    out.extend((names.len() as u16).to_le_bytes());
    out.extend((names.len() as u16).to_le_bytes());
    out.extend((cd.len() as u32).to_le_bytes());
    out.extend(cd_off.to_le_bytes());
    out.extend([0, 0]);
    out
}
fn wav() -> Vec<u8> {
    let data = rnd(5, 2000);
    let mut f = b"RIFF".to_vec();
    f.extend((36 + data.len() as u32).to_le_bytes());
    f.extend(b"WAVEfmt ");
    f.extend([
        16, 0, 0, 0, 1, 0, 1, 0, 0x44, 0xAC, 0, 0, 0x88, 0x58, 1, 0, 2, 0, 16, 0,
    ]);
    f.extend(b"data");
    f.extend((data.len() as u32).to_le_bytes());
    f.extend(data);
    f
}

fn place(files: &[&[u8]], total: usize) -> (Vec<u8>, Vec<u64>) {
    let mut disk = rnd(99, total).iter().map(|_| 0u8).collect::<Vec<u8>>();
    let mut offs = vec![];
    let mut at = 4096usize;
    for f in files {
        disk[at..at + f.len()].copy_from_slice(f);
        offs.push(at as u64);
        at = (at + f.len()).div_ceil(4096) * 4096 + 4096;
    }
    (disk, offs)
}

fn scan_mem(disk: Vec<u8>) -> (MemSource, Vec<FoundFile>) {
    let src = MemSource(disk);
    let mut v = vec![];
    let mut id = 0;
    carve(
        &src,
        &CarveOptions::default(),
        &AtomicBool::new(false),
        &mut id,
        &mut |_, _| {},
        &mut |f| v.push(f),
    )
    .unwrap();
    (src, v)
}

#[test]
fn at_least_forty_file_types() {
    let t = all_types();
    assert!(t.len() >= 40, "only {} types: {t:?}", t.len());
    assert!(SIGS.len() >= 40);
    for must in [
        "jpg", "png", "gif", "pdf", "doc", "docx", "xlsx", "pptx", "zip", "rar", "7z", "mp3",
        "mp4", "mkv", "avi", "wav", "sqlite", "pst", "exe", "elf",
    ] {
        assert!(t.contains(&must), "{must} missing");
    }
}

#[test]
fn carves_known_formats_byte_exact() {
    let docx = zip(&["[Content_Types].xml", "word/document.xml"]);
    let xlsx = zip(&["[Content_Types].xml", "xl/workbook.xml"]);
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("jpg", jpeg(3000)),
        ("png", png(900)),
        ("pdf", pdf()),
        ("gif", gif()),
        ("docx", docx),
        ("xlsx", xlsx),
        ("wav", wav()),
        ("zip", zip(&["a.txt", "b.txt"])),
    ];
    let refs: Vec<&[u8]> = files.iter().map(|f| f.1.as_slice()).collect();
    let (disk, offs) = place(&refs, 1 << 20);
    let (src, found) = scan_mem(disk);
    for ((ext, data), off) in files.iter().zip(offs) {
        let f = found
            .iter()
            .find(|f| f.extents[0].offset == off)
            .unwrap_or_else(|| panic!("{ext} at {off} not found: {found:#?}"));
        assert_eq!(&f.kind, ext, "type of {ext}");
        assert_eq!(f.size as usize, data.len(), "size of {ext}");
        let dir = tempfile::tempdir().unwrap();
        let x = extract_file(&src, f, dir.path(), false).unwrap();
        assert_eq!(x.sha256, sha(data), "{ext} content");
    }
}

#[test]
fn does_not_report_garbage() {
    // random data must not yield any file with a valid structure
    let (_, found) = scan_mem(rnd(1234, 4 << 20));
    assert!(
        found.is_empty(),
        "false positives on random data: {found:?}"
    );
    let (_, found) = scan_mem(vec![0u8; 1 << 20]);
    assert!(found.is_empty());
}

#[test]
fn truncated_file_is_not_reported_as_complete() {
    let j = jpeg(5000);
    let (_, found) = scan_mem(place(&[&j[..j.len() - 100]], 1 << 17).0);
    assert!(
        found.iter().all(|f| f.kind != "jpg" || f.quality < 95),
        "{found:?}"
    );
}

#[test]
fn reassembles_a_two_piece_jpeg() {
    let j = jpeg(60_000);
    let cut = 8192 * 3;
    let mut disk = vec![0u8; 1 << 20];
    disk[4096..4096 + cut].copy_from_slice(&j[..cut]);
    // another file begins right where the first piece ends
    let other = pdf();
    disk[4096 + cut..4096 + cut + other.len()].copy_from_slice(&other);
    let second = 401_408;
    disk[second..second + j.len() - cut].copy_from_slice(&j[cut..]);
    let (src, found) = scan_mem(disk);
    let f = found.iter().find(|f| f.kind == "jpg").expect("jpeg found");
    assert!(f.is_fragmented(), "{f:?}");
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        extract_file(&src, f, dir.path(), false).unwrap().sha256,
        sha(&j)
    );
}

#[test]
fn extraction_names_cannot_escape() {
    assert_eq!(safe_name("../../etc/passwd"), "passwd");
    assert_eq!(safe_name("..\\..\\win.ini"), "win.ini");
    assert_eq!(safe_name(""), "unnamed");
    assert_eq!(safe_name("..."), "unnamed");
    assert!(!safe_name("a<b>:c|d?.txt").contains(['<', '>', ':', '|', '?']));
    let src = MemSource(vec![1u8; 100]);
    let f = FoundFile {
        id: 1,
        origin: Origin::Ntfs,
        name: "../../evil".into(),
        path: "/../../x/../evil".into(),
        kind: String::new(),
        size: 10,
        modified_unix: None,
        deleted: true,
        extents: vec![Extent { offset: 0, len: 10 }],
        inline_data: None,
        quality: 90,
        note: String::new(),
    };
    let dir = tempfile::tempdir().unwrap();
    let x = extract_file(&src, &f, dir.path(), true).unwrap();
    assert!(x.path.starts_with(dir.path()), "{:?}", x.path);
}

#[test]
fn sparse_extents_and_inline_data_extract() {
    let src = MemSource((0..=255).collect());
    let f = FoundFile {
        id: 1,
        origin: Origin::Ntfs,
        name: "a".into(),
        path: String::new(),
        kind: String::new(),
        size: 12,
        modified_unix: None,
        deleted: true,
        extents: vec![
            Extent { offset: 4, len: 4 },
            Extent {
                offset: u64::MAX,
                len: 4,
            },
            Extent { offset: 20, len: 4 },
        ],
        inline_data: None,
        quality: 90,
        note: String::new(),
    };
    let dir = tempfile::tempdir().unwrap();
    let x = extract_file(&src, &f, dir.path(), false).unwrap();
    assert_eq!(
        std::fs::read(x.path).unwrap(),
        [4, 5, 6, 7, 0, 0, 0, 0, 20, 21, 22, 23]
    );
    let g = FoundFile {
        inline_data: Some(b"tiny".to_vec()),
        extents: vec![],
        size: 4,
        ..f
    };
    assert_eq!(
        std::fs::read(extract_file(&src, &g, dir.path(), false).unwrap().path).unwrap(),
        b"tiny"
    );
}

#[test]
fn destination_on_source_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let img = d.path().join("disk.img");
    std::fs::write(&img, vec![0u8; 4096]).unwrap();
    let inside = d.path().join("x");
    std::fs::create_dir(&inside).unwrap();
    // mounted source: destination below one of its mount points
    assert!(check_destination(&img, &inside, &[d.path().to_string_lossy().into_owned()]).is_err());
    assert!(check_destination(&img, &inside, &["[SWAP]".into(), String::new()]).is_ok());
    // refusal must not create anything, even for a not-yet-existing nested destination
    let nested = inside.join("a/b/c");
    assert!(check_destination(&img, &nested, &[d.path().to_string_lossy().into_owned()]).is_err());
    assert!(!inside.join("a").exists());
    // a not-yet-existing destination elsewhere is fine
    let other = tempfile::tempdir().unwrap();
    assert!(check_destination(&img, &other.path().join("new/dir"), &[]).is_ok());
    // destination being the source itself
    assert!(check_destination(&img, &img, &[]).is_err());
}

#[test]
fn session_roundtrip_and_resume_equals_full_scan() {
    let (disk, _) = place(&[&jpeg(2000), &png(500), &pdf(), &wav()], 4 << 20);
    let d = tempfile::tempdir().unwrap();
    let img = d.path().join("d.img");
    std::fs::write(&img, &disk).unwrap();
    let src = FileSource::open(&img, None).unwrap();
    let opts = ScanOptions {
        quick: false,
        ..Default::default()
    };
    let cancel = AtomicBool::new(false);
    let mut full = Session::new("x", src.size());
    run_scan(&src, &mut full, &opts, None, &cancel, &mut |_, _, _| {}).unwrap();
    let sp = d.path().join("s.json");
    let mut part = Session::new("x", src.size());
    run_scan(
        &src,
        &mut part,
        &ScanOptions {
            carve_limit: Some(16384),
            ..opts.clone()
        },
        Some(&sp),
        &cancel,
        &mut |_, _, _| {},
    )
    .unwrap();
    assert!(part.files.len() < full.files.len() && !part.carve_done);
    let mut loaded = Session::load(&sp).unwrap();
    run_scan(
        &src,
        &mut loaded,
        &opts,
        Some(&sp),
        &cancel,
        &mut |_, _, _| {},
    )
    .unwrap();
    let key = |s: &Session| {
        s.files
            .iter()
            .map(|f| (f.extents[0].offset, f.size))
            .collect::<Vec<_>>()
    };
    assert_eq!(key(&loaded), key(&full));
    assert!(loaded.carve_done);
    // a session for another source size is refused
    let other = MemSource(vec![0; 100]);
    assert!(run_scan(&other, &mut loaded, &opts, None, &cancel, &mut |_, _, _| {}).is_err());
}

#[test]
fn dedup_prefers_quick_entry_and_reassembled_carve() {
    let mk = |o: Origin, off: u64, ext: Vec<Extent>, del: bool| FoundFile {
        id: 0,
        origin: o,
        name: String::new(),
        path: String::new(),
        kind: String::new(),
        size: 100,
        modified_unix: None,
        deleted: del,
        extents: if ext.is_empty() {
            vec![Extent {
                offset: off,
                len: 100,
            }]
        } else {
            ext
        },
        inline_data: None,
        quality: 50,
        note: String::new(),
    };
    let mut v = vec![
        mk(Origin::Ntfs, 10, vec![], true),
        mk(Origin::Carve, 10, vec![], false),
        mk(Origin::Carve, 99, vec![], false),
    ];
    dedup(&mut v);
    assert_eq!(v.len(), 2);
    // FAT guess at the same start as a reassembled carve: the carve wins
    let mut v = vec![
        mk(Origin::Fat, 10, vec![], true),
        mk(
            Origin::Carve,
            10,
            vec![
                Extent {
                    offset: 10,
                    len: 40,
                },
                Extent {
                    offset: 500,
                    len: 60,
                },
            ],
            false,
        ),
    ];
    dedup(&mut v);
    assert_eq!((v.len(), v[0].origin), (1, Origin::Carve));
}

#[test]
fn image_copy_is_exact_and_tolerates_bad_sectors() {
    struct Bad(MemSource);
    impl ReadOnlySource for Bad {
        fn size(&self) -> u64 {
            self.0.size()
        }
        fn read_at(&self, o: u64, b: &mut [u8]) -> std::io::Result<usize> {
            if o < 2048 && o + b.len() as u64 > 1024 {
                return Err(std::io::Error::other("bad sector"));
            }
            self.0.read_at(o, b)
        }
    }
    let data = rnd(5, 100_000);
    let d = tempfile::tempdir().unwrap();
    let good = create_image(
        &MemSource(data.clone()),
        &d.path().join("a.img"),
        4096,
        &AtomicBool::new(false),
        &mut |_, _| {},
    )
    .unwrap();
    assert_eq!(good.sha256, sha(&data));
    assert_eq!(std::fs::read(d.path().join("a.img")).unwrap(), data);
    let rep = create_image(
        &Bad(MemSource(data.clone())),
        &d.path().join("b.img"),
        4096,
        &AtomicBool::new(false),
        &mut |_, _| {},
    )
    .unwrap();
    assert_eq!(rep.bad_ranges, vec![(1024, 1024)], "{:?}", rep.bad_ranges);
    let out = std::fs::read(d.path().join("b.img")).unwrap();
    assert_eq!(&out[..1024], &data[..1024]);
    assert!(out[1024..2048].iter().all(|&b| b == 0));
    assert_eq!(&out[2048..], &data[2048..]);
    // refuses to overwrite an existing image
    assert!(create_image(
        &MemSource(data),
        &d.path().join("a.img"),
        4096,
        &AtomicBool::new(false),
        &mut |_, _| {}
    )
    .is_err());
}

#[cfg(unix)]
proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// Whatever the disk looks like, scanning + extracting never modifies the source:
    /// the image is read-only on disk (mode 0444), so a write would fail, and its hash and mtime must not move.
    #[test]
    fn recovery_never_writes_to_source(seed in any::<u64>(), n_files in 0usize..5, junk in 0usize..60_000) {
        use std::os::unix::fs::PermissionsExt;
        let all = [jpeg(1500), png(300), pdf(), wav(), zip(&["a"])];
        let refs: Vec<&[u8]> = all.iter().take(n_files).map(|v| v.as_slice()).collect();
        let (mut disk, _) = place(&refs, 1 << 18);
        let noise = rnd(seed, junk);
        let tail = disk.len() - junk - 1;
        disk[tail..tail + junk].copy_from_slice(&noise);
        let d = tempfile::tempdir().unwrap();
        let img = d.path().join("d.img");
        std::fs::write(&img, &disk).unwrap();
        std::fs::set_permissions(&img, std::fs::Permissions::from_mode(0o444)).unwrap();
        let m0 = std::fs::metadata(&img).unwrap().modified().unwrap();
        let src = FileSource::open(&img, None).unwrap();
        let h0 = hash_source(&src).unwrap();
        let mut s = Session::new("img", src.size());
        run_scan(&src, &mut s, &ScanOptions::default(), None, &AtomicBool::new(false), &mut |_, _, _| {}).unwrap();
        dedup(&mut s.files);
        let out = d.path().join("out");
        let rep = recover_files(&src, &s.files, &out, true);
        prop_assert!(rep.iter().all(|r| r.error.is_none()));
        prop_assert_eq!(hash_source(&src).unwrap(), h0);
        prop_assert_eq!(std::fs::metadata(&img).unwrap().modified().unwrap(), m0);
        prop_assert_eq!(std::fs::read(&img).unwrap(), disk);
    }
}
