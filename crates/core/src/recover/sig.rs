//! Signature table for deep-scan carving. One entry may yield several file types (e.g. ZIP -> docx/xlsx/jar...).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sizer {
    /// Unknown length: ends at the next known header, a long zero run, or `max`.
    Max,
    Jpeg,
    Png,
    Gif,
    Bmp,
    Pdf,
    Zip,
    Ole2,
    Riff,
    Mp4,
    Mp3,
    SevenZ,
    Sqlite,
    Elf,
    Pe,
    Gzip,
    Ogg,
    Iso,
    Tar,
    Cab,
    Regf,
    Pst,
    Midi,
    Mkv,
    Dex,
    Rtf,
}

#[derive(Debug, Clone, Copy)]
pub struct Sig {
    pub name: &'static str,
    pub ext: &'static str,
    pub header: &'static [u8],
    /// Byte offset of `header` from the start of the file.
    pub off: usize,
    pub min: u64,
    pub max: u64,
    pub sizer: Sizer,
}

const MB: u64 = 1 << 20;

macro_rules! s {
    ($n:expr, $e:expr, $h:expr, $o:expr, $min:expr, $max:expr, $z:expr) => {
        Sig { name: $n, ext: $e, header: $h, off: $o, min: $min, max: $max, sizer: $z }
    };
}

pub const SIGS: &[Sig] = &[
    s!(
        "JPEG image",
        "jpg",
        &[0xFF, 0xD8, 0xFF],
        0,
        128,
        64 * MB,
        Sizer::Jpeg
    ),
    s!(
        "PNG image",
        "png",
        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A],
        0,
        67,
        128 * MB,
        Sizer::Png
    ),
    s!(
        "GIF image (87a)",
        "gif",
        b"GIF87a",
        0,
        14,
        64 * MB,
        Sizer::Gif
    ),
    s!(
        "GIF image (89a)",
        "gif",
        b"GIF89a",
        0,
        14,
        64 * MB,
        Sizer::Gif
    ),
    s!("BMP image", "bmp", b"BM", 0, 26, 128 * MB, Sizer::Bmp),
    s!(
        "TIFF image (LE)",
        "tif",
        &[b'I', b'I', 0x2A, 0x00],
        0,
        64,
        64 * MB,
        Sizer::Max
    ),
    s!(
        "TIFF image (BE)",
        "tif",
        &[b'M', b'M', 0x00, 0x2A],
        0,
        64,
        64 * MB,
        Sizer::Max
    ),
    s!("Photoshop PSD", "psd", b"8BPS", 0, 64, 128 * MB, Sizer::Max),
    s!(
        "RIFF (WAV/AVI/WEBP)",
        "riff",
        b"RIFF",
        0,
        44,
        4096 * MB,
        Sizer::Riff
    ),
    s!("PDF document", "pdf", b"%PDF-", 0, 64, 256 * MB, Sizer::Pdf),
    s!(
        "ZIP container (zip/docx/xlsx/pptx/odt/jar/apk)",
        "zip",
        &[b'P', b'K', 3, 4],
        0,
        30,
        1024 * MB,
        Sizer::Zip
    ),
    s!(
        "OLE2 (doc/xls/ppt)",
        "ole",
        &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1],
        0,
        512,
        256 * MB,
        Sizer::Ole2
    ),
    s!(
        "RTF document",
        "rtf",
        b"{\\rtf1",
        0,
        16,
        64 * MB,
        Sizer::Rtf
    ),
    s!(
        "MP3 audio (ID3)",
        "mp3",
        b"ID3",
        0,
        1024,
        128 * MB,
        Sizer::Mp3
    ),
    s!(
        "MP3 audio (frame sync)",
        "mp3",
        &[0xFF, 0xFB],
        0,
        4096,
        128 * MB,
        Sizer::Mp3
    ),
    s!("FLAC audio", "flac", b"fLaC", 0, 64, 256 * MB, Sizer::Max),
    s!("Ogg container", "ogg", b"OggS", 0, 64, 512 * MB, Sizer::Ogg),
    s!("MIDI", "mid", b"MThd", 0, 22, 8 * MB, Sizer::Midi),
    s!("MP4/MOV/M4A", "mp4", b"ftyp", 4, 32, 4096 * MB, Sizer::Mp4),
    s!(
        "Matroska/WebM",
        "mkv",
        &[0x1A, 0x45, 0xDF, 0xA3],
        0,
        256,
        4096 * MB,
        Sizer::Mkv
    ),
    s!(
        "Flash video",
        "flv",
        &[b'F', b'L', b'V', 1],
        0,
        64,
        512 * MB,
        Sizer::Max
    ),
    s!(
        "ASF/WMV/WMA",
        "wmv",
        &[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11],
        0,
        512,
        1024 * MB,
        Sizer::Max
    ),
    s!(
        "7-Zip archive",
        "7z",
        &[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C],
        0,
        32,
        4096 * MB,
        Sizer::SevenZ
    ),
    s!(
        "RAR archive (v1.5-4)",
        "rar",
        &[b'R', b'a', b'r', b'!', 0x1A, 0x07, 0x00],
        0,
        20,
        1024 * MB,
        Sizer::Max
    ),
    s!(
        "RAR archive (v5)",
        "rar",
        &[b'R', b'a', b'r', b'!', 0x1A, 0x07, 0x01, 0x00],
        0,
        20,
        1024 * MB,
        Sizer::Max
    ),
    s!(
        "GZIP",
        "gz",
        &[0x1F, 0x8B, 0x08],
        0,
        18,
        64 * MB,
        Sizer::Gzip
    ),
    s!("BZIP2", "bz2", b"BZh", 0, 40, 64 * MB, Sizer::Max),
    s!(
        "XZ",
        "xz",
        &[0xFD, b'7', b'z', b'X', b'Z', 0x00],
        0,
        32,
        64 * MB,
        Sizer::Max
    ),
    s!(
        "TAR archive",
        "tar",
        b"ustar",
        257,
        512,
        1024 * MB,
        Sizer::Tar
    ),
    s!(
        "Microsoft Cabinet",
        "cab",
        b"MSCF",
        0,
        36,
        512 * MB,
        Sizer::Cab
    ),
    s!(
        "ISO 9660 image",
        "iso",
        b"CD001",
        0x8001,
        0x8800,
        8192 * MB,
        Sizer::Iso
    ),
    s!(
        "Zstandard",
        "zst",
        &[0x28, 0xB5, 0x2F, 0xFD],
        0,
        16,
        64 * MB,
        Sizer::Max
    ),
    s!(
        "SQLite database",
        "sqlite",
        b"SQLite format 3\0",
        0,
        512,
        4096 * MB,
        Sizer::Sqlite
    ),
    s!("Outlook PST", "pst", b"!BDN", 0, 512, 4096 * MB, Sizer::Pst),
    s!(
        "Windows registry hive",
        "regf",
        b"regf",
        0,
        4096,
        512 * MB,
        Sizer::Regf
    ),
    s!(
        "Windows event log",
        "evtx",
        b"ElfFile\0",
        0,
        4096,
        512 * MB,
        Sizer::Max
    ),
    s!(
        "Windows executable (EXE/DLL)",
        "exe",
        b"MZ",
        0,
        512,
        512 * MB,
        Sizer::Pe
    ),
    s!(
        "ELF binary",
        "elf",
        &[0x7F, b'E', b'L', b'F'],
        0,
        64,
        512 * MB,
        Sizer::Elf
    ),
    s!(
        "Mach-O 64",
        "macho",
        &[0xCF, 0xFA, 0xED, 0xFE],
        0,
        64,
        256 * MB,
        Sizer::Max
    ),
    s!(
        "Java class",
        "class",
        &[0xCA, 0xFE, 0xBA, 0xBE, 0x00, 0x00],
        0,
        64,
        8 * MB,
        Sizer::Max
    ),
    s!(
        "Android DEX",
        "dex",
        b"dex\n0",
        0,
        112,
        256 * MB,
        Sizer::Dex
    ),
    s!(
        "Windows shortcut",
        "lnk",
        &[0x4C, 0, 0, 0, 0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46],
        0,
        76,
        MB,
        Sizer::Max
    ),
    s!(
        "PCAP (LE)",
        "pcap",
        &[0xD4, 0xC3, 0xB2, 0xA1],
        0,
        24,
        512 * MB,
        Sizer::Max
    ),
    s!(
        "PCAP (BE)",
        "pcap",
        &[0xA1, 0xB2, 0xC3, 0xD4],
        0,
        24,
        512 * MB,
        Sizer::Max
    ),
];

/// Every distinct file type the carver can report (subtypes included).
pub fn all_types() -> Vec<&'static str> {
    let mut v: Vec<&str> = SIGS
        .iter()
        .map(|s| s.ext)
        .filter(|e| !["riff", "ole", "zip"].contains(e))
        .collect();
    v.extend([
        "wav", "avi", "webp", "doc", "xls", "ppt", "zip", "docx", "xlsx", "pptx", "odt", "ods",
        "odp", "jar", "apk", "mov", "m4a", "dll", "webm",
    ]);
    v.sort_unstable();
    v.dedup();
    v
}
