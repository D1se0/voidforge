#!/usr/bin/env python3
"""Deterministic recovery corpus.  gen DIR --seed N | place DIR MOUNT | delete MOUNT | eval MANIFEST RECOVERED_DIR [--carved-only]"""
import hashlib, io, json, os, random, shutil, sqlite3, struct, subprocess, sys, zipfile, zlib

def sha(b): return hashlib.sha256(b).hexdigest()

def jpeg(r, n):
    body = bytearray()
    while len(body) < n:
        b = r.randrange(256)
        body.append(b)
        if b == 0xFF: body.append(0)
    sof = b"\xff\xc0" + struct.pack(">HBHHB", 17, 8, 64, 64, 3) + b"\x01\x11\x00\x02\x11\x01\x03\x11\x01"
    app0 = b"\xff\xe0" + struct.pack(">H", 16) + b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0"
    sos = b"\xff\xda" + struct.pack(">HB", 12, 3) + b"\x01\x00\x02\x11\x03\x11\x00\x3f\x00"
    return b"\xff\xd8" + app0 + sof + sos + bytes(body) + b"\xff\xd9"

def png(r, n):
    raw = bytes(r.randrange(256) for _ in range(min(n, 1 << 16)))
    w = 64; h = max(1, len(raw) // (w * 3 + 1))
    raw = (b"\0" + raw[:w * 3]) * 1 + raw[w * 3:]
    rows = b"".join(b"\0" + bytes(r.randrange(256) for _ in range(w * 3)) for _ in range(max(1, n // (w * 3))))
    def ch(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    h = len(rows) // (w * 3 + 1)
    return b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + ch(b"IDAT", zlib.compress(rows, 0)) + ch(b"IEND", b"")

def pdf(r, n):
    txt = "".join(r.choice("abcdefghijklmnopqrstuvwxyz ") for _ in range(n))
    return ("%PDF-1.4\n1 0 obj<</Type/Catalog>>endobj\n" + f"% {txt}\n" + "trailer<</Root 1 0 R>>\nstartxref\n0\n%%EOF\n").encode()

def zipb(r, n, names):
    bio = io.BytesIO()
    with zipfile.ZipFile(bio, "w", zipfile.ZIP_STORED) as z:
        for nm in names:
            zi = zipfile.ZipInfo(nm, (2024, 1, 1, 0, 0, 0))
            z.writestr(zi, bytes(r.randrange(256) for _ in range(n // len(names))) if not nm.endswith(".xml") else b"<x/>")
    return bio.getvalue()

def mp3(r, n):
    frames = max(10, n // 417)
    id3 = b"ID3\x03\x00\x00\x00\x00\x00\x00"
    return id3 + b"".join(b"\xff\xfb\x90\x00" + bytes(r.randrange(256) for _ in range(413)) for _ in range(frames))

def mp4(r, n):
    ftyp = struct.pack(">I", 24) + b"ftypisom\0\0\2\0isomiso2"
    moov = struct.pack(">I", 16) + b"moov" + b"\0" * 8
    mdat = struct.pack(">I", 8 + n) + b"mdat" + bytes(r.randrange(256) for _ in range(n))
    return ftyp + moov + mdat

def sqlite_db(r, n, path):
    if os.path.exists(path): os.remove(path)
    c = sqlite3.connect(path); c.execute("pragma page_size=4096"); c.execute("create table t(a integer, b text)")
    for i in range(max(10, n // 60)): c.execute("insert into t values(?,?)", (i, "".join(r.choice("abcdef") for _ in range(40))))
    c.commit(); c.close()
    d = open(path, "rb").read(); os.remove(path); return d

def txt(r, n): return "".join(r.choice("abcdefghij klmnop\n") for _ in range(n)).encode()

def sevenz(r, n, tmp):
    src = os.path.join(tmp, "p.bin"); open(src, "wb").write(bytes(r.randrange(256) for _ in range(n)))
    os.utime(src, (1700000000, 1700000000))
    out = os.path.join(tmp, "o.7z")
    if os.path.exists(out): os.remove(out)
    subprocess.run(["7z", "a", "-mx0", "-mhc=off", "-bd", out, src], check=True, stdout=subprocess.DEVNULL)
    d = open(out, "rb").read(); os.remove(src); os.remove(out); return d

def gen(dest, seed):
    r = random.Random(seed); os.makedirs(dest, exist_ok=True)
    tmp = os.path.join(dest, ".tmp"); os.makedirs(tmp, exist_ok=True)
    K = 1024; M = K * K
    spec = [  # name, type, size, fragmented
        ("photo1.jpg", "jpg", 180 * K, False), ("photo2.jpg", "jpg", 60 * K, False), ("big_photo.jpg", "jpg", 3 * M, True),
        ("image1.png", "png", 90 * K, False), ("image2.png", "png", 400 * K, False),
        ("report.pdf", "pdf", 150 * K, False), ("book.pdf", "pdf", 2 * M, True),
        ("letter.docx", "docx", 80 * K, False), ("budget.xlsx", "xlsx", 70 * K, False),
        ("archive.zip", "zip", 600 * K, False), ("backup.zip", "zip", 2 * M, True),
        ("song.mp3", "mp3", 900 * K, False), ("podcast.mp3", "mp3", 3 * M, True),
        ("clip.mp4", "mp4", 1 * M, False), ("movie.mp4", "mp4", 4 * M, True),
        ("data.sqlite", "sqlite", 300 * K, False), ("notes.txt", "txt", 40 * K, False), ("log.txt", "txt", 700 * K, False),
        ("pack.7z", "7z", 500 * K, False), ("pack2.7z", "7z", 2 * M, True),
    ]
    man = []
    for name, t, size, frag in spec:
        if t == "jpg": d = jpeg(r, size)
        elif t == "png": d = png(r, size)
        elif t == "pdf": d = pdf(r, size)
        elif t == "docx": d = zipb(r, size, ["[Content_Types].xml", "word/document.xml", "word/media/a.bin"])
        elif t == "xlsx": d = zipb(r, size, ["[Content_Types].xml", "xl/workbook.xml", "xl/media/a.bin"])
        elif t == "zip": d = zipb(r, size, ["a.bin", "b.bin"])
        elif t == "mp3": d = mp3(r, size)
        elif t == "mp4": d = mp4(r, size)
        elif t == "sqlite": d = sqlite_db(r, size, os.path.join(tmp, "x.db"))
        elif t == "txt": d = txt(r, size)
        elif t == "7z": d = sevenz(r, size, tmp)
        sub = "docs" if t in ("pdf", "docx", "xlsx", "txt") else "media" if t in ("jpg", "png", "mp3", "mp4") else "data"
        os.makedirs(os.path.join(dest, sub), exist_ok=True)
        open(os.path.join(dest, sub, name), "wb").write(d)
        man.append({"name": name, "path": f"{sub}/{name}", "type": t, "size": len(d), "sha256": sha(d), "fragmented": frag})
    shutil.rmtree(tmp)
    json.dump({"seed": seed, "files": man}, open(os.path.join(dest, "manifest.json"), "w"), indent=1)
    print(f"corpus: {len(man)} files, {sum(f['size'] for f in man)} bytes")

def place(corpus, mount):
    """Copy the corpus; files marked fragmented are written in interleaved 64 KiB chunks (fsync each) so the FS has to split them."""
    man = json.load(open(os.path.join(corpus, "manifest.json")))["files"]
    for f in man:
        if not f["fragmented"]:
            p = os.path.join(mount, f["path"]); os.makedirs(os.path.dirname(p), exist_ok=True)
            shutil.copyfile(os.path.join(corpus, f["path"]), p)
    # Every fragmented file is written in two halves, all first halves before any second half:
    # each file ends up in exactly 2 fragments, separated by the other files' first halves.
    frag = [f for f in man if f["fragmented"]]
    outs = []
    for f in frag:
        p = os.path.join(mount, f["path"]); os.makedirs(os.path.dirname(p), exist_ok=True)
        data = open(os.path.join(corpus, f["path"]), "rb").read()
        h = (len(data) // 2) // 4096 * 4096
        d = open(p, "wb"); d.write(data[:h]); d.flush(); os.fsync(d.fileno()); outs.append((d, data[h:]))
    for d, rest in outs:
        d.write(rest); d.flush(); os.fsync(d.fileno()); d.close()
    os.sync()

def evaluate(manifest, rec):
    man = json.load(open(manifest))["files"]
    want = {f["sha256"]: f for f in man}
    got = {}
    total = 0
    for root, _, fs in os.walk(rec):
        for n in fs:
            p = os.path.join(root, n)
            if not os.path.isfile(p) or p.endswith(".json"): continue
            total += 1
            h = hashlib.sha256(open(p, "rb").read()).hexdigest()
            got.setdefault(h, p)
    res = {"by_type": {}, "recovered_files": total}
    for t in sorted({f["type"] for f in man}):
        fs = [f for f in man if f["type"] == t]
        ok = [f for f in fs if f["sha256"] in got]
        res["by_type"][t] = {"expected": len(fs), "exact": len(ok), "recall": round(len(ok) / len(fs), 3),
                             "frag_expected": sum(f["fragmented"] for f in fs), "frag_exact": sum(f["fragmented"] for f in ok)}
    hits = sum(1 for h in got if h in want)
    res["exact_total"] = hits; res["expected_total"] = len(man)
    res["recall"] = round(hits / len(man), 3)
    res["precision"] = round(sum(1 for h in got if h in want) / max(1, len(got)), 3)
    print(json.dumps(res, indent=1))

if __name__ == "__main__":
    c = sys.argv[1]
    if c == "gen": gen(sys.argv[2], int(sys.argv[sys.argv.index("--seed") + 1]) if "--seed" in sys.argv else 1)
    elif c == "place": place(sys.argv[2], sys.argv[3])
    elif c == "eval": evaluate(sys.argv[2], sys.argv[3])
