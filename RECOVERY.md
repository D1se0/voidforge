# VOIDFORGE — Data recovery (phase 5)

Everything under `crates/core/src/recover/` works through the `ReadOnlySource` trait: it has **no write method**,
sources are opened `O_RDONLY` (Windows: raw devices with sector-aligned reads), and recovered files can only be
written to a destination that `check_destination` accepted (never inside the source image, never on a filesystem
mounted from the source device). Recovery never needs `VOIDFORGE_ALLOW_DESTRUCTIVE`.

## Commands

```
voidforge image    --source DEV|FILE --dest FILE            # sector clone + SHA-256, bad sectors zero-filled and listed
voidforge recover partitions --source S [--deep]            # table (GPT/MBR) or lost partitions by FS signature
voidforge recover scan    --source S --session S.json [--no-quick] [--no-deep] [--only-deleted]
                          [--types jpg,pdf] [--stop-at BYTES] [--fresh]
voidforge recover list    --session S.json [--json]
voidforge recover extract --source S --session S.json --dest DIR [--ids 1,2] [--min-quality N]
                          [--only-deleted] [--keep-paths] [--verify-source] [--report R.json]
voidforge recover types
```

`scan` is resumable: the session file (atomic rename on every save) stores the quick-scan result and the carving
offset; running `scan` again with the same `--session` continues where it stopped (`--stop-at` simulates an
interruption). `extract --verify-source` hashes the whole source before and after (exit code 5 if it changed).
`--report` writes a JSON report with per-file SHA-256, origin, quality and the source hashes.

## What it does

| Stage | Source of truth | Gives |
|---|---|---|
| Partitions | GPT/MBR; else signature scan of every sector (NTFS, exFAT, FAT, ext2/3/4, XFS, Btrfs, swap) | partition list + `sfdisk` script to rebuild the table (never applied) |
| Quick – NTFS | `$MFT` records (fixups, `$FILE_NAME`, `$DATA` runs, resident data), parent chain for paths | deleted + live files with name, path, mtime, fragmented runs |
| Quick – FAT/exFAT | directory entries (LFN, deleted `0xE5`/`0x05`, deleted directories), FAT chains | names/paths; deleted files assume contiguous clusters |
| Quick – ext2/3/4 | inode tables (`dtime`), extent tree / block map, directory entries incl. slack, older inode copies in the journal | names when the parent dir survives |
| Deep (carving) | 44 signatures / 60+ types; per-format length walkers (JPEG, PNG with CRC, GIF, PDF, ZIP→docx/xlsx/pptx/odt/jar/apk, OLE2→doc/xls/ppt, RIFF→wav/avi/webp, MP4/MOV, MP3, 7z with CRC, SQLite, ELF, PE…) | files by content, no names |
| Fragmentation | two-piece reassembly for JPEG and MP3 (structure walker + cut points where another file starts + validation incl. zero-padded tail) | `[fragmented]` entries, quality 60 |

`quality` (0–100) is an estimate: 100 = live file, ~90 = deleted with intact metadata, lower when clusters are assumed,
the data was compressed (NTFS), or the metadata copy is old.

## Honest limits (also shown by `scan`)

* Zero-filled, overwritten or securely erased data **cannot** be recovered. A disk wiped with `voidforge wipe` yields 0 files (tested).
* SSD/NVMe with TRIM, or `mkfs` with discard (`mkfs.ext4` default on SSDs / loop files): the blocks are gone (tested: 0 files).
* ext4: a delete clears the extent tree; only inodes whose map survives (small files, journal copies) are recoverable by metadata. Deep scan covers the rest for known formats. Journal copies may predate the last write (quality 45).
* Linux `ntfs3` zeroes MFT records on delete, `ntfs-3g` and Windows keep them: recovery after deleting through `ntfs3` is carving only.
* FAT/exFAT deleted files lose their cluster chain: fragmented ones can only be reassembled by deep scan (JPEG/MP3).
* Formats without an internal length (txt, tar without markers, raw) cannot be carved; fragmented files other than JPEG/MP3 are not reassembled; more than two fragments are not.
* NTFS compressed/encrypted files are returned raw.

* `--size N` limits the examined/hashed area to the first N bytes. Deep scans of whole raw Windows disks are slow (≈20 GB took >50 min in the test VM); scope them with `--size` or scan an image.
