import { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { useApp } from "../lib/state";
import { useI18n } from "../lib/i18n";
import { Badge, Meter } from "../components/ui";
import { fmtBytes } from "../lib/format";
import { appendCells } from "../lib/anim";
import { b64ToBytes, buildTree, CAT_COLOR, CAT_ICON, applyFilters, category, chunkIds, hexRows, isCarved, looksLikeText, MIME, type TreeNode, type Filters } from "../lib/recover";
import type { FoundFile } from "../lib/types";
import { AdvicePanel, TagChips } from "../components/Advice";

void appendCells;
const field = "mt-1 w-full rounded-sm border border-carbon-500 bg-carbon-900 px-3 py-2 font-mono text-steel-200 focus:border-ember-500";
const PAGE = 150;

function Radar({ label, percent }: { label: string; percent: number }) {
  return (
    <div className="flex flex-wrap items-center gap-8" role="status" aria-live="polite">
      <svg viewBox="-100 -100 200 200" className="w-56" aria-hidden>
        {[90, 66, 42, 18].map((r) => <circle key={r} r={r} fill="none" stroke="#272c35" strokeWidth="1" />)}
        <line x1="-100" x2="100" stroke="#272c35" /><line y1="-100" y2="100" stroke="#272c35" />
        <motion.g animate={{ rotate: 360 }} transition={{ repeat: Infinity, duration: 3, ease: "linear" }}>
          <path d="M0 0 L90 0 A90 90 0 0 0 63.6 -63.6 Z" fill="url(#sweep)" />
          <line x2="90" stroke="#35e0d0" strokeWidth="2" />
        </motion.g>
        <defs><radialGradient id="sweep" cx="0" cy="0" r="1"><stop offset="0" stopColor="#35e0d0" stopOpacity=".05" /><stop offset="1" stopColor="#35e0d0" stopOpacity=".5" /></radialGradient></defs>
        {[[40, -30], [-55, 20], [20, 60], [-20, -62], [62, 30]].map(([x, y], i) => <motion.circle key={i} cx={x} cy={y} r="3" fill="#ff8a2b" animate={{ opacity: [0, 1, 0] }} transition={{ repeat: Infinity, duration: 3, delay: i * 0.55 }} />)}
      </svg>
      <div className="min-w-[240px] flex-1 space-y-3"><div className="font-mono text-lg text-signal-400">{label}</div><Meter value={percent} label="scan" /><div className="font-mono text-sm text-steel-400">{percent.toFixed(0)} %</div></div>
    </div>
  );
}

function Tree({ node, sel, onSel, depth = 0 }: { node: TreeNode; sel: string; onSel: (p: string) => void; depth?: number }) {
  const [open, setOpen] = useState(depth < 1);
  const kids = [...node.kids.values()].sort((a, b) => a.name.localeCompare(b.name));
  const active = sel === node.path;
  return (
    <li role="treeitem" aria-expanded={kids.length ? open : undefined} aria-selected={active}>
      <div className={`flex items-center gap-1 rounded-sm px-1 py-[3px] font-mono text-[13px] ${active ? "bg-ember-500/15 text-ember-300" : "text-steel-300 hover:bg-carbon-700"}`} style={{ paddingLeft: 4 + depth * 12 }}>
        <button className="w-4 text-steel-400" aria-label={open ? "collapse" : "expand"} disabled={!kids.length} onClick={() => setOpen(!open)}>{kids.length ? (open ? "▾" : "▸") : "·"}</button>
        <button className="flex flex-1 items-center justify-between gap-2 truncate text-left" onClick={() => onSel(node.path)}>
          <span className="truncate">{depth === 0 ? "▣ todo" : (node.name.startsWith("⟨") ? "🔎 " : "▤ ") + node.name}</span><span className="text-[11px] text-steel-400">{node.count}</span>
        </button>
      </div>
      <AnimatePresence initial={false}>{open && kids.length > 0 && (
        <motion.ul role="group" initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} className="overflow-hidden">
          {kids.map((k) => <Tree key={k.path} node={k} sel={sel} onSel={onSel} depth={depth + 1} />)}
        </motion.ul>)}</AnimatePresence>
    </li>
  );
}

function Preview({ file, source, session }: { file?: FoundFile; source: string; session: string }) {
  const { backend } = useApp();
  const { t } = useI18n();
  const [data, setData] = useState<{ bytes: Uint8Array; b64: string; truncated: boolean } | null>(null);
  const [err, setErr] = useState<string>();
  useEffect(() => {
    setData(null); setErr(undefined);
    if (!file) return;
    let live = true;
    const img = category(file.kind) === "image";
    backend.call({ op: "recover_preview", source: { kind: "device", device_id: source }, session, file_id: file.id, max_bytes: img ? 1 << 20 : 64 * 1024 })
      .then((r) => { if (!live) return; if (r.ok) setData({ bytes: b64ToBytes(r.result.base64), b64: r.result.base64, truncated: r.result.truncated }); else setErr(r.error.message); })
      .catch((e) => live && setErr(String(e)));
    return () => { live = false; };
  }, [file?.id, source, session]); // eslint-disable-line react-hooks/exhaustive-deps
  if (!file) return <div className="grid h-full min-h-[240px] place-items-center text-center text-steel-400"><div><div className="text-4xl">◇</div>{t("r_pick")}</div></div>;
  const cat = category(file.kind);
  const url = data && MIME[file.kind.toLowerCase()] ? `data:${MIME[file.kind.toLowerCase()]};base64,${data.b64}` : null;
  const text = data && !url && looksLikeText(data.bytes) ? new TextDecoder().decode(data.bytes) : null;
  return (
    <motion.div key={file.id} initial={{ opacity: 0, y: 10 }} animate={{ opacity: 1, y: 0 }} className="space-y-3">
      <div className="grid min-h-[190px] place-items-center overflow-hidden rounded-sm border border-carbon-600 bg-carbon-900">
        {err ? <p className="p-3 text-danger-400">{err}</p>
          : !data ? <motion.div animate={{ opacity: [0.3, 1, 0.3] }} transition={{ repeat: Infinity, duration: 1.2 }} className="font-mono text-signal-400">…</motion.div>
          : url ? <img src={url} alt={file.name} className="max-h-72 w-full object-contain" />
          : text !== null ? <pre className="max-h-72 w-full overflow-auto whitespace-pre-wrap p-3 font-mono text-[12px] text-steel-200">{text}</pre>
          : <div className="w-full overflow-auto p-3 font-mono text-[11px] leading-5" aria-label="hex">{hexRows(data.bytes, 256).map((r) => <div key={r.off} className="whitespace-pre"><span className="text-steel-400">{r.off.toString(16).padStart(6, "0")}  </span>{r.hex.map((h, i) => <span key={i} className={h === "00" ? "text-carbon-500" : "text-ember-300"}>{h} </span>)}<span className="text-signal-400"> {r.ascii}</span></div>)}</div>}
      </div>
      {data?.truncated && <p className="font-mono text-[11px] text-steel-400">{t("r_truncated")}</p>}
      <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 font-mono text-[12px]">
        <dt className="text-steel-400">{t("r_name")}</dt><dd className="break-all text-steel-200">{file.name}</dd>
        <dt className="text-steel-400">{t("r_path")}</dt><dd className="break-all text-steel-300">{file.path || "—"}</dd>
        <dt className="text-steel-400">{t("r_type")}</dt><dd><span style={{ color: CAT_COLOR[cat] }}>{CAT_ICON[cat]} {file.kind.toUpperCase()}</span></dd>
        <dt className="text-steel-400">{t("r_size")}</dt><dd>{fmtBytes(file.size)}</dd>
        {file.modified_unix ? <><dt className="text-steel-400">{t("r_date")}</dt><dd>{new Date(file.modified_unix * 1000).toLocaleString()}</dd></> : null}
        <dt className="text-steel-400">{t("quality")}</dt><dd><span className="inline-block h-2 w-24 bg-carbon-700 align-middle"><span className="block h-2" style={{ width: `${file.quality}%`, background: file.quality > 80 ? "#5be584" : file.quality > 50 ? "#e0a63a" : "#ff4d5e" }} /></span> {file.quality} %</dd>
        <dt className="text-steel-400">{t("r_origin")}</dt><dd>{isCarved(file) ? t("carved") : t("r_fs")}{file.deleted ? ` · ${t("deleted")}` : ""}{(file.extents?.length ?? 0) > 1 ? ` · ${t("r_fragmented")}` : ""}</dd>
      </dl>
    </motion.div>
  );
}

export function RecoverScreen() {
  const { backend, devices, nav, trackJob, onJob, outRoot, jobs } = useApp();
  const { t } = useI18n();
  const [src, setSrc] = useState(nav.device ?? "");
  const [quick, setQuick] = useState(true);
  const [deep, setDeep] = useState(true);
  const [onlyDel, setOnlyDel] = useState(false);
  const [phase, setPhase] = useState<"idle" | "scanning" | "results">("idle");
  const [scanPct, setScanPct] = useState(0);
  const [scanLabel, setScanLabel] = useState("");
  const [files, setFiles] = useState<FoundFile[]>([]);
  const [notes, setNotes] = useState<string[]>([]);
  const [session, setSession] = useState("");
  const [err, setErr] = useState<string>();
  const [fl, setFl] = useState<Filters>({ q: "", kinds: new Set(), onlyDeleted: false, minQuality: 0, folder: "" });
  const [sel, setSel] = useState<Set<number>>(new Set());
  const [focus, setFocus] = useState<number>();
  const [view, setView] = useState<"list" | "grid">("list");
  const [shown, setShown] = useState(PAGE);
  const [dest, setDest] = useState("");
  const [keepPaths, setKeepPaths] = useState(true);
  const [verifySrc, setVerifySrc] = useState(true);
  const [ex, setEx] = useState<{ pct: number; cur: string; done: number; total: number; result?: any; running: boolean } | null>(null);
  const unsub = useRef<() => void>();

  useEffect(() => { if (!src && devices[0]) setSrc(nav.device ?? devices[0].id); }, [devices, src, nav.device]);
  useEffect(() => { setDest(`${outRoot}/recovered-${src || "disk"}`); }, [outRoot, src]);
  useEffect(() => () => unsub.current?.(), []);
  void jobs;

  const tree = useMemo(() => buildTree(files), [files]);
  const kinds = useMemo(() => { const m = new Map<string, number>(); files.forEach((f) => m.set(f.kind, (m.get(f.kind) ?? 0) + 1)); return [...m.entries()].sort((a, b) => b[1] - a[1]); }, [files]);
  const visible = useMemo(() => applyFilters(files, fl), [files, fl]);
  useEffect(() => setShown(PAGE), [fl]);
  const focusFile = files.find((f) => f.id === focus);
  const selBytes = useMemo(() => files.filter((f) => sel.has(f.id)).reduce((a, f) => a + f.size, 0), [files, sel]);

  const scan = async () => {
    setErr(undefined); setPhase("scanning"); setScanPct(0); setScanLabel(t("r_starting")); setFiles([]); setSel(new Set()); setFocus(undefined); setEx(null);
    const sess = `${outRoot}/sessions/${src}-${Date.now()}.json`; setSession(sess);
    const r = await backend.call({ op: "recover_scan", source: { kind: "device", device_id: src }, session: sess, quick, deep, only_deleted: onlyDel });
    if (!r.ok) { setErr(r.error.message); setPhase("idle"); return; }
    const j = r.result.job_id as number; trackJob(j, `scan ${src}`, "recover");
    unsub.current?.();
    unsub.current = onJob(j, async (e) => {
      if (e.event === "progress") { setScanPct(e.data?.overall_percent ?? (e.data?.total ? (e.data.done * 100) / e.data.total : 0)); setScanLabel(String(e.data?.phase ?? "")); }
      else if (e.event === "job_done") {
        if (e.status === "failed") { setErr(e.result?.error ?? "scan failed"); setPhase("idle"); return; }
        const l = await backend.call({ op: "recover_list", session: sess });
        if (!l.ok) { setErr(l.error.message); setPhase("idle"); return; }
        setFiles(l.result.files); setNotes(e.result?.notes ?? []); setPhase("results");
      }
    });
  };

  const runExtract = async (ids: number[] | null) => {
    setErr(undefined);
    const list = ids ?? files.map((f) => f.id);
    const total = list.length; let doneAll = 0; let okAll = 0; let failAll = 0; let unchanged: boolean | null = null; let sha = "";
    setEx({ pct: 0, cur: "", done: 0, total, running: true });
    for (const chunk of chunkIds(list)) {
      const r = await backend.call({ op: "recover_extract", source: { kind: "device", device_id: src }, session, dest, ids: chunk, keep_paths: keepPaths, verify_source: verifySrc });
      if (!r.ok) { setErr(r.error.message); setEx(null); return; }
      const j = r.result.job_id as number; trackJob(j, "extract", "recover");
      const res: any = await new Promise((resolve) => {
        const off = onJob(j, (e) => {
          if (e.event === "progress" && e.data?.phase === "extract") setEx({ pct: ((doneAll + e.data.files_done) * 100) / total, cur: e.data.current, done: doneAll + e.data.files_done, total, running: true });
          else if (e.event === "job_done") { off(); resolve(e); }
        });
      });
      if (res.status === "failed") { setErr(res.result?.error ?? "extract failed"); setEx(null); return; }
      doneAll += chunk.length; okAll += res.result?.extracted ?? 0; failAll += res.result?.failed ?? 0;
      if (res.result?.source_unchanged != null) unchanged = (unchanged ?? true) && res.result.source_unchanged; sha = res.result?.source_sha256 ?? sha;
    }
    setEx({ pct: 100, cur: "", done: total, total, running: false, result: { extracted: okAll, failed: failAll, source_unchanged: unchanged, source_sha256: sha, destination: dest } });
  };

  const toggle = (id: number) => setSel((s) => { const n = new Set(s); n.has(id) ? n.delete(id) : n.add(id); return n; });
  const allVisibleSelected = visible.length > 0 && visible.every((f) => sel.has(f.id));
  const page = visible.slice(0, shown);

  return (
    <section aria-labelledby="r-title" className="space-y-5">
      <div><h2 id="r-title" className="font-mono text-xl uppercase tracking-widest text-ember-300">{t("recover_title")}</h2><p className="text-signal-400">{t("recover_ro")}</p></div>
      {err && <p role="alert" className="border-l-4 border-danger-500 bg-danger-500/10 p-3 text-danger-400">{t("error")}: {err}</p>}

      {phase !== "scanning" && devices.find((d) => d.id === src)?.profile && (
        <div><TagChips p={devices.find((d) => d.id === src)?.profile} /><div className="mt-2"><AdvicePanel advice={devices.find((d) => d.id === src)!.profile!.recover} /></div></div>
      )}
      {phase !== "scanning" && (
        <div className="panel grid gap-4 lg:grid-cols-[2fr_auto_auto] lg:items-end">
          <label className="block"><span className="label">{t("step_device")}</span>
            <select className={field} value={src} onChange={(e) => setSrc(e.target.value)}>{devices.map((d) => <option key={d.id} value={d.id}>{d.id} · {d.model} · {fmtBytes(d.size_bytes)}</option>)}</select></label>
          <fieldset className="flex flex-wrap gap-4 pb-2" aria-label={t("r_options")}>
            <label className="flex items-center gap-2"><input type="checkbox" className="accent-orange-500" checked={quick} onChange={(e) => setQuick(e.target.checked)} />{t("r_quick")}</label>
            <label className="flex items-center gap-2"><input type="checkbox" className="accent-orange-500" checked={deep} onChange={(e) => setDeep(e.target.checked)} />{t("r_deep")}</label>
            <label className="flex items-center gap-2"><input type="checkbox" className="accent-orange-500" checked={onlyDel} onChange={(e) => setOnlyDel(e.target.checked)} />{t("r_onlydel")}</label>
          </fieldset>
          <button className="btn-primary" disabled={!src || (!quick && !deep)} onClick={scan}>{phase === "results" ? t("r_rescan") : t("scan")}</button>
        </div>
      )}

      {phase === "scanning" && <div className="panel"><Radar label={`${t("r_scanning")} ${src} · ${scanLabel}`} percent={scanPct} /></div>}

      {phase === "results" && (
        <>
          {notes.length > 0 && <details className="panel text-sm text-steel-300"><summary className="cursor-pointer font-mono text-steel-200">{t("r_notes")}</summary><ul className="mt-2 list-disc space-y-1 pl-5">{notes.map((n) => <li key={n}>{n}</li>)}</ul></details>}
          {files.length === 0 && <div className="panel text-center text-steel-300"><div className="text-4xl">∅</div>{t("r_empty")}</div>}
          {files.length > 0 && (
            <div className="grid gap-4 xl:grid-cols-[230px_minmax(0,1fr)_320px]">
              <nav className="panel max-h-[620px] overflow-auto" aria-label={t("r_folders")}><div className="label mb-2">{t("r_folders")}</div><ul role="tree"><Tree node={tree} sel={fl.folder} onSel={(p) => setFl({ ...fl, folder: p })} /></ul></nav>

              <div className="space-y-3">
                <div className="panel space-y-3">
                  <div className="flex flex-wrap items-center gap-3">
                    <input type="search" className={`${field} !mt-0 max-w-xs`} placeholder={t("r_search")} aria-label={t("r_search")} value={fl.q} onChange={(e) => setFl({ ...fl, q: e.target.value })} />
                    <label className="flex items-center gap-2 text-sm"><input type="checkbox" className="accent-orange-500" checked={fl.onlyDeleted} onChange={(e) => setFl({ ...fl, onlyDeleted: e.target.checked })} />{t("r_onlydel")}</label>
                    <label className="flex items-center gap-2 text-sm">{t("quality")} ≥ {fl.minQuality}<input type="range" min={0} max={100} step={5} value={fl.minQuality} aria-label={t("quality")} onChange={(e) => setFl({ ...fl, minQuality: +e.target.value })} className="accent-orange-500" /></label>
                    <div className="ml-auto flex gap-1" role="group" aria-label={t("r_view")}>
                      {(["list", "grid"] as const).map((v) => <button key={v} aria-pressed={view === v} onClick={() => setView(v)} className={`rounded-sm border px-2 py-1 font-mono text-xs ${view === v ? "border-ember-500 text-ember-300" : "border-carbon-500 text-steel-400"}`}>{v === "list" ? "≡" : "▦"}</button>)}
                    </div>
                  </div>
                  <div className="flex flex-wrap gap-1.5" aria-label={t("r_types")}>
                    {kinds.map(([k, n]) => { const on = fl.kinds.has(k); return <button key={k} aria-pressed={on} onClick={() => { const s = new Set(fl.kinds); on ? s.delete(k) : s.add(k); setFl({ ...fl, kinds: s }); }} className="rounded-sm border px-2 py-0.5 font-mono text-[11px] uppercase" style={{ borderColor: on ? CAT_COLOR[category(k)] : "#3a414d", color: on ? CAT_COLOR[category(k)] : "#7d8696", background: on ? CAT_COLOR[category(k)] + "18" : undefined }}>{k} <span className="opacity-70">{n}</span></button>; })}
                  </div>
                  <div className="font-mono text-xs text-steel-400" aria-live="polite">{visible.length} / {files.length} {t("found")}</div>
                </div>

                {view === "list" ? (
                  <div className="panel !p-0 overflow-hidden"><table className="w-full text-left font-mono text-[13px]">
                    <thead className="bg-carbon-900 text-steel-400"><tr><th className="w-9 p-2"><input type="checkbox" aria-label={t("r_selvisible")} className="accent-orange-500" checked={allVisibleSelected} onChange={() => setSel(allVisibleSelected ? new Set() : new Set(visible.map((f) => f.id)))} /></th><th>{t("r_name")}</th><th>{t("r_type")}</th><th className="text-right">{t("r_size")}</th><th>{t("quality")}</th><th /></tr></thead>
                    <tbody>{page.map((f, i) => { const cat = category(f.kind); return (
                      <motion.tr key={f.id} initial={{ opacity: 0, x: -10 }} animate={{ opacity: 1, x: 0 }} transition={{ delay: Math.min(i, 12) * 0.02 }} onClick={() => setFocus(f.id)} aria-selected={focus === f.id}
                        className={`cursor-pointer border-t border-carbon-600 ${focus === f.id ? "bg-ember-500/10" : "hover:bg-carbon-700/60"}`}>
                        <td className="p-2" onClick={(e) => e.stopPropagation()}><input type="checkbox" aria-label={f.name} className="accent-orange-500" checked={sel.has(f.id)} onChange={() => toggle(f.id)} /></td>
                        <td className="max-w-[260px] truncate py-1.5" title={f.path || f.name}><span style={{ color: CAT_COLOR[cat] }}>{CAT_ICON[cat]}</span> {f.name}</td>
                        <td className="uppercase text-steel-300">{f.kind}</td><td className="text-right text-steel-300">{fmtBytes(f.size)}</td>
                        <td><span className="inline-block h-1.5 w-14 bg-carbon-700 align-middle"><span className="block h-1.5" style={{ width: `${f.quality}%`, background: f.quality > 80 ? "#5be584" : f.quality > 50 ? "#e0a63a" : "#ff4d5e" }} /></span></td>
                        <td><Badge tone={f.deleted ? "ember" : "muted"}>{isCarved(f) ? t("carved") : f.deleted ? t("deleted") : t("r_intact")}</Badge></td>
                      </motion.tr>); })}</tbody></table></div>
                ) : (
                  <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4">{page.map((f, i) => { const cat = category(f.kind); return (
                    <motion.button key={f.id} initial={{ opacity: 0, scale: 0.9 }} animate={{ opacity: 1, scale: 1 }} transition={{ delay: Math.min(i, 16) * 0.015 }} whileHover={{ y: -3 }} onClick={() => setFocus(f.id)} aria-pressed={focus === f.id}
                      className={`panel !p-3 text-left ${focus === f.id ? "shadow-forge" : ""}`} style={{ borderColor: sel.has(f.id) ? CAT_COLOR[cat] : undefined }}>
                      <div className="grid h-16 place-items-center text-3xl" style={{ color: CAT_COLOR[cat] }}>{CAT_ICON[cat]}</div>
                      <div className="truncate font-mono text-[12px]">{f.name}</div><div className="font-mono text-[11px] text-steel-400">{fmtBytes(f.size)} · {f.quality}%</div>
                      <label className="mt-1 flex items-center gap-1 text-[11px]" onClick={(e) => e.stopPropagation()}><input type="checkbox" aria-label={f.name} className="accent-orange-500" checked={sel.has(f.id)} onChange={() => toggle(f.id)} />{t("r_select")}</label>
                    </motion.button>); })}</div>
                )}
                {visible.length > shown && <button className="btn-ghost w-full" onClick={() => setShown(shown + PAGE)}>{t("r_more")} ({visible.length - shown})</button>}
                {visible.length === 0 && <p className="text-center text-steel-400">{t("r_nomatch")}</p>}
              </div>

              <aside className="panel max-h-[760px] overflow-auto" aria-label={t("r_preview")}><div className="label mb-3">{t("r_preview")}</div><Preview file={focusFile} source={src} session={session} /></aside>
            </div>
          )}

          {files.length > 0 && (
            <div className="panel sticky bottom-3 z-20 space-y-3 border-ember-500/40 bg-carbon-900/95">
              <div className="grid gap-3 lg:grid-cols-[1fr_auto] lg:items-end">
                <label className="block"><span className="label">{t("dest")}</span><input className={field} value={dest} onChange={(e) => setDest(e.target.value)} aria-label={t("dest")} /></label>
                <div className="flex flex-wrap gap-4 pb-2 text-sm"><label className="flex items-center gap-2"><input type="checkbox" className="accent-orange-500" checked={keepPaths} onChange={(e) => setKeepPaths(e.target.checked)} />{t("r_keeppaths")}</label><label className="flex items-center gap-2"><input type="checkbox" className="accent-orange-500" checked={verifySrc} onChange={(e) => setVerifySrc(e.target.checked)} />{t("r_verifysrc")}</label></div>
              </div>
              <div className="flex flex-wrap items-center gap-3">
                <button className="btn-primary" disabled={!focusFile || !dest || ex?.running} onClick={() => runExtract([focusFile!.id])}>{t("r_one")}</button>
                <button className="btn-primary" disabled={!sel.size || !dest || ex?.running} onClick={() => runExtract([...sel])}>{t("r_sel")} ({sel.size} · {fmtBytes(selBytes)})</button>
                <button className="btn-primary" disabled={!visible.length || !dest || ex?.running} onClick={() => runExtract(visible.map((f) => f.id))}>{t("r_filtered")} ({visible.length})</button>
                <button className="btn-danger" disabled={!dest || ex?.running} onClick={() => runExtract(null)}>{t("r_all")} ({files.length})</button>
                {sel.size > 0 && <button className="btn-ghost" onClick={() => setSel(new Set())}>{t("r_clear")}</button>}
              </div>
              <AnimatePresence>{ex && (
                <motion.div initial={{ opacity: 0, height: 0 }} animate={{ opacity: 1, height: "auto" }} exit={{ opacity: 0, height: 0 }} className="space-y-2 overflow-hidden" role="status" aria-live="polite">
                  <Meter value={ex.pct} label={t("progress")} />
                  {ex.running ? <div className="font-mono text-sm text-signal-400"><motion.span key={ex.cur} initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }}>▸ {ex.cur}</motion.span> · {ex.done}/{ex.total}</div>
                    : <motion.div initial={{ scale: 0.97 }} animate={{ scale: 1 }} className="flex flex-wrap items-center gap-3 font-mono text-sm">
                        <Badge tone={ex.result.failed ? "ember" : "ok"}>✓ {ex.result.extracted} {t("r_done")}{ex.result.failed ? ` · ${ex.result.failed} ${t("r_failed")}` : ""}</Badge>
                        {ex.result.source_unchanged === true && <Badge tone="signal">{t("r_unchanged")}</Badge>}
                        {ex.result.source_unchanged === false && <Badge tone="danger">{t("r_changed")}</Badge>}
                        <span className="break-all text-steel-300">→ {ex.result.destination}</span>
                        <button className="btn-ghost" onClick={() => setEx(null)}>{t("r_close")}</button></motion.div>}
                </motion.div>)}</AnimatePresence>
            </div>
          )}
        </>
      )}
    </section>
  );
}
