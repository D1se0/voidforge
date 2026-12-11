import type { FoundFile } from "./types";

export type Category = "image" | "doc" | "audio" | "video" | "archive" | "code" | "other";
const CAT: Record<string, Category> = {
  jpg: "image", jpeg: "image", png: "image", gif: "image", bmp: "image", webp: "image", tif: "image", psd: "image",
  pdf: "doc", doc: "doc", docx: "doc", xls: "doc", xlsx: "doc", ppt: "doc", pptx: "doc", odt: "doc", ods: "doc", odp: "doc", rtf: "doc", txt: "doc", pst: "doc",
  mp3: "audio", wav: "audio", flac: "audio", ogg: "audio", m4a: "audio", mid: "audio",
  mp4: "video", avi: "video", mkv: "video", mov: "video", wmv: "video", flv: "video", webm: "video",
  zip: "archive", rar: "archive", "7z": "archive", gz: "archive", bz2: "archive", xz: "archive", zst: "archive", tar: "archive", iso: "archive", cab: "archive",
  exe: "code", dll: "code", elf: "code", jar: "code", apk: "code", dex: "code", class: "code", sqlite: "code", macho: "code", evtx: "code", regf: "code", pcap: "code", lnk: "code",
};
export const category = (kind: string): Category => CAT[kind.toLowerCase()] ?? "other";
export const CAT_COLOR: Record<Category, string> = { image: "#35e0d0", doc: "#ff8a2b", audio: "#c792ea", video: "#ff4d5e", archive: "#e0a63a", code: "#5be584", other: "#7d8696" };
export const CAT_ICON: Record<Category, string> = { image: "▣", doc: "▤", audio: "♪", video: "▶", archive: "▥", code: "⌘", other: "◇" };
export const isCarved = (f: FoundFile) => String(f.origin).toLowerCase() === "carve";
export const MIME: Record<string, string> = { jpg: "image/jpeg", jpeg: "image/jpeg", png: "image/png", gif: "image/gif", bmp: "image/bmp", webp: "image/webp" };

export interface TreeNode { name: string; path: string; count: number; bytes: number; kids: Map<string, TreeNode> }
export const CARVE_ROOT = "⟨carving⟩";

/** Directory path of a found file; carved files (no path) are grouped by detected type under a virtual folder. */
export function dirOf(f: FoundFile): string[] {
  if (isCarved(f) || !f.path) return [CARVE_ROOT, f.kind.toUpperCase()];
  return f.path.split("/").filter(Boolean).slice(0, -1);
}

export function buildTree(files: FoundFile[]): TreeNode {
  const root: TreeNode = { name: "/", path: "", count: 0, bytes: 0, kids: new Map() };
  for (const f of files) {
    let n = root; n.count++; n.bytes += f.size;
    let p = "";
    for (const seg of dirOf(f)) {
      p += "/" + seg;
      let k = n.kids.get(seg);
      if (!k) { k = { name: seg, path: p, count: 0, bytes: 0, kids: new Map() }; n.kids.set(seg, k); }
      k.count++; k.bytes += f.size; n = k;
    }
  }
  return root;
}

export const inFolder = (f: FoundFile, folder: string) => !folder || ("/" + dirOf(f).join("/") + "/").startsWith(folder + "/");

export interface Filters { q: string; kinds: Set<string>; onlyDeleted: boolean; minQuality: number; folder: string }
export function applyFilters(files: FoundFile[], fl: Filters): FoundFile[] {
  const q = fl.q.trim().toLowerCase();
  return files.filter((f) => (!q || f.name.toLowerCase().includes(q) || f.path.toLowerCase().includes(q)) && (!fl.kinds.size || fl.kinds.has(f.kind)) && (!fl.onlyDeleted || f.deleted || isCarved(f)) && f.quality >= fl.minQuality && inFolder(f, fl.folder));
}

/** Splits ids into request-sized chunks (a request line is limited to 64 KiB). */
export function chunkIds(ids: number[], n = 4000): number[][] {
  const out: number[][] = []; for (let i = 0; i < ids.length; i += n) out.push(ids.slice(i, i + n)); return out;
}

export function looksLikeText(b: Uint8Array): boolean {
  if (!b.length) return false;
  const t = new TextDecoder("utf-8").decode(b.slice(0, 2048));
  let bad = 0;
  for (const ch of t) { const c = ch.codePointAt(0)!; if (c === 0xfffd || (c < 32 && c !== 9 && c !== 10 && c !== 13)) bad++; }
  return bad / Math.max(1, t.length) < 0.02;
}
export function b64ToBytes(b64: string): Uint8Array { const s = atob(b64); const u = new Uint8Array(s.length); for (let i = 0; i < s.length; i++) u[i] = s.charCodeAt(i); return u; }
export function hexRows(b: Uint8Array, max = 256): { off: number; hex: string[]; ascii: string }[] {
  const rows = []; for (let o = 0; o < Math.min(b.length, max); o += 16) { const r = b.slice(o, o + 16); rows.push({ off: o, hex: [...r].map((x) => x.toString(16).padStart(2, "0")), ascii: [...r].map((x) => (x >= 32 && x < 127 ? String.fromCharCode(x) : ".")).join("") }); }
  return rows;
}
