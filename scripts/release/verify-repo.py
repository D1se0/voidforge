#!/usr/bin/env python3
"""Checks that an assembled repository tree is self-consistent: every package file exists and matches the hash the signed
metadata promises. (Signatures themselves are checked by gpg/apt/rpm; this guards the assembly step.)
usage: verify-repo.py <repo-root>   (contains apt/ and rpm/)"""
import gzip, hashlib, os, re, sys, xml.etree.ElementTree as ET

root = sys.argv[1]
bad = 0
def fail(m):
    global bad; bad += 1; print("FAIL:", m)
def sha(path, algo="sha256"):
    h = hashlib.new(algo)
    with open(path, "rb") as f:
        for c in iter(lambda: f.read(1 << 20), b""): h.update(c)
    return h.hexdigest()

# ---- apt
apt = os.path.join(root, "apt")
rel = open(os.path.join(apt, "dists/stable/Release")).read()
for line in re.findall(r"^ ([0-9a-f]{64}) +(\d+) (\S+)$", rel, re.M):
    digest, size, name = line
    p = os.path.join(apt, "dists/stable", name)
    if not os.path.exists(p): fail("Release lists missing file " + name); continue
    if sha(p) != digest or os.path.getsize(p) != int(size): fail("Release hash mismatch for " + name)
pk = open(os.path.join(apt, "dists/stable/main/binary-amd64/Packages")).read().strip().split("\n\n")
n_deb = 0
for stanza in pk:
    f = dict(l.split(": ", 1) for l in stanza.splitlines() if ": " in l and not l.startswith(" "))
    p = os.path.join(apt, f["Filename"]); n_deb += 1
    if not os.path.exists(p): fail("Packages lists missing file " + f["Filename"]); continue
    if sha(p) != f["SHA256"] or os.path.getsize(p) != int(f["Size"]): fail("deb hash mismatch " + f["Filename"])
if not n_deb: fail("apt repository has no packages")

# ---- rpm
rpm = os.path.join(root, "rpm")
md = ET.parse(os.path.join(rpm, "repodata/repomd.xml")).getroot()
ns = {"r": "http://linux.duke.edu/metadata/repo"}
for d in md.findall("r:data", ns):
    loc = d.find("r:location", ns).get("href"); chk = d.find("r:checksum", ns)
    p = os.path.join(rpm, loc)
    if sha(p, chk.get("type")) != chk.text: fail("repomd checksum mismatch for " + loc)
prim = [d for d in md.findall("r:data", ns) if d.get("type") == "primary"][0].find("r:location", ns).get("href")
cn = {"c": "http://linux.duke.edu/metadata/common"}
tree = ET.fromstring(gzip.open(os.path.join(rpm, prim)).read())
n_rpm = 0
for pkg in tree.findall("c:package", cn):
    n_rpm += 1
    href = pkg.find("c:location", cn).get("href"); chk = pkg.find("c:checksum", cn)
    p = os.path.join(rpm, href)
    if not os.path.exists(p): fail("primary.xml lists missing rpm " + href); continue
    if sha(p, chk.get("type")) != chk.text: fail("rpm hash mismatch " + href)
if not n_rpm: fail("rpm repository has no packages")
print(f"apt: {n_deb} package(s), rpm: {n_rpm} package(s), problems: {bad}")
sys.exit(1 if bad else 0)
