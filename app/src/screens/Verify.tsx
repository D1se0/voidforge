import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { useApp } from "../lib/state";
import { useI18n } from "../lib/i18n";
import { DiskMap, MapLegend } from "../components/DiskMap";
import { Hexdump } from "../components/Hexdump";
import { Badge, Meter } from "../components/ui";
import { appendCells, fmtOffset, pct, useCountUp } from "../lib/anim";
import { fmtBytes, fmtEta } from "../lib/format";
import type { InspectReport } from "../lib/types";

const field = "mt-1 w-full rounded-sm border border-carbon-500 bg-carbon-900 px-3 py-2 font-mono text-steel-200 focus:border-ember-500";

const PL0 = { pathLength: 0 }, PL1 = { pathLength: 1 };
function Verdict({ r }: { r: InspectReport }) {
  const { t } = useI18n();
  const clean = r.all_zero;
  const col = clean ? "#5be584" : r.cancelled ? "#7d8696" : "#ff8a2b";
  return (
    <motion.div initial={{ opacity: 0, scale: 0.96 }} animate={{ opacity: 1, scale: 1 }} role="status" data-testid="verdict"
      className="panel flex flex-wrap items-center gap-6" style={{ borderColor: col, boxShadow: `0 0 40px ${col}33` }}>
      <svg width="96" height="96" viewBox="0 0 96 96" aria-hidden>
        <motion.circle cx="48" cy="48" r="42" fill="none" stroke={col} strokeWidth="5" strokeLinecap="round" initial={PL0 as any} animate={PL1 as any} transition={{ duration: 0.9 }} />
        <motion.circle cx="48" cy="48" r="42" fill="none" stroke={col} strokeWidth="2" animate={{ scale: [1, 1.18], opacity: [0.6, 0] }} transition={{ repeat: Infinity, duration: 1.8 }} style={{ transformOrigin: "48px 48px" }} />
        {clean
          ? <motion.path d="M28 50 L43 64 L69 34" fill="none" stroke={col} strokeWidth="7" strokeLinecap="round" strokeLinejoin="round" initial={PL0 as any} animate={PL1 as any} transition={{ delay: 0.7, duration: 0.5 }} />
          : <motion.path d="M48 26 V54 M48 66 V68" fill="none" stroke={col} strokeWidth="7" strokeLinecap="round" initial={PL0 as any} animate={PL1 as any} transition={{ delay: 0.7, duration: 0.5 }} />}
      </svg>
      <div className="min-w-[260px] flex-1">
        <div className="font-mono text-2xl font-bold tracking-widest" style={{ color: col }}>{r.cancelled ? t("v_cancelled") : clean ? t("v_clean") : t("v_dirty")}</div>
        <p className="mt-1 text-steel-300">
          {r.cancelled ? t("v_cancelled_sub") : clean ? `${t("v_clean_sub")} (${fmtBytes(r.total_bytes)}).` : `${(100 - r.zero_percent).toFixed(r.zero_percent > 99.9 ? 4 : 2)} % ${t("v_dirty_sub")}${r.first_nonzero != null ? ` ${t("v_first_at")} ${fmtOffset(r.first_nonzero)}` : ""}.`}
        </p>
        {!r.cancelled && r.unreadable_bytes > 0 && <p className="mt-1 text-danger-400">{fmtBytes(r.unreadable_bytes)} {t("v_unreadable")}</p>}
      </div>
    </motion.div>
  );
}

function Gauge({ bits }: { bits: number }) {
  const { t } = useI18n();
  const v = useCountUp(bits, 1100);
  const a = -90 + (Math.min(8, v) / 8) * 180;
  return (
    <figure aria-label={`${t("st_entropy")}: ${bits.toFixed(2)} / 8`} className="text-center">
      <svg viewBox="0 0 120 70" className="mx-auto w-40">
        <defs><linearGradient id="eg" x1="0" x2="1"><stop offset="0" stopColor="#12433a" /><stop offset=".5" stopColor="#e0a63a" /><stop offset="1" stopColor="#ff5a1f" /></linearGradient></defs>
        <path d="M10 60 A50 50 0 0 1 110 60" fill="none" stroke="url(#eg)" strokeWidth="9" strokeLinecap="round" />
        <g transform={`rotate(${a} 60 60)`}><line x1="60" y1="60" x2="60" y2="18" stroke="#d6dbe3" strokeWidth="2.5" strokeLinecap="round" /></g>
        <circle cx="60" cy="60" r="4" fill="#d6dbe3" />
      </svg>
      <figcaption className="font-mono text-lg text-steel-200">{v.toFixed(2)} <span className="text-steel-400 text-xs">/ 8 bit</span></figcaption>
      <div className="label">{t("st_entropy")}</div>
    </figure>
  );
}

function StatCard({ label, value, unit, tone }: { label: string; value: number; unit?: string; tone?: string }) {
  const v = useCountUp(value, 900);
  return <div className="panel"><div className="label">{label}</div><div className={`mt-1 font-mono text-2xl ${tone ?? "text-steel-200"}`}>{v.toFixed(v < 10 && v % 1 ? 2 : v < 100 ? 1 : 0)}{unit}</div></div>;
}

export function VerifyScreen() {
  const { backend, devices, nav, jobs, trackJob, onJob, refresh } = useApp();
  const { t } = useI18n();
  const [dev, setDev] = useState(nav.device ?? "");
  const [cellsN, setCellsN] = useState(1024);
  const [hash, setHash] = useState(true);
  const [map, setMap] = useState("");
  const [job, setJob] = useState<number>();
  const [prog, setProg] = useState<{ done: number; total: number; t0: number }>();
  const [report, setReport] = useState<InspectReport>();
  const [err, setErr] = useState<string>();
  const [sample, setSample] = useState(0);
  const [copied, setCopied] = useState(false);
  const unsub = useRef<() => void>();
  const started = useRef(false);

  useEffect(() => { void refresh(); }, [refresh]);
  useEffect(() => { if (!dev && devices[0]) setDev(nav.device ?? devices[0].id); }, [devices, dev, nav.device]);
  useEffect(() => () => unsub.current?.(), []);

  const start = async (id = dev) => {
    setErr(undefined); setReport(undefined); setMap(""); setProg(undefined); setSample(0);
    unsub.current?.();
    const r = await backend.call({ op: "inspect", source: { kind: "device", device_id: id }, cells: cellsN, hash });
    if (!r.ok) return setErr(r.error.message);
    const j = r.result.job_id as number; setJob(j); trackJob(j, `verify ${id}`, "verify");
    const t0 = performance.now();
    unsub.current = onJob(j, (e) => {
      if (e.event === "progress" && e.data?.phase === "inspect") {
        setMap((m) => appendCells(m, e.data.cells_from, e.data.cells));
        setProg({ done: e.data.done, total: e.data.total, t0 });
      } else if (e.event === "job_done") {
        if (e.result?.report) { setReport(e.result.report); setMap(e.result.report.cells); }
        else setErr(e.result?.error ?? "failed");
      }
    });
  };
  // arrive here from "Verify now" after a wipe: start immediately
  useEffect(() => { if (nav.auto && dev && !started.current) { started.current = true; void start(dev); } }, [nav.auto, dev]); // eslint-disable-line react-hooks/exhaustive-deps

  const d = devices.find((x) => x.id === dev);
  const running = job != null && !report && !err;
  const elapsed = prog ? (performance.now() - prog.t0) / 1000 : 0;
  const speed = prog && elapsed > 0.2 ? prog.done / elapsed / 1e6 : 0;
  const eta = prog && speed > 0 ? (prog.total - prog.done) / (speed * 1e6) : null;
  const expected = report ? report.cells.length : Math.min(cellsN, d ? Math.max(16, cellsN) : cellsN);
  const cellBytes = report?.cell_bytes ?? Math.ceil((d?.size_bytes ?? 1) / cellsN);
  void jobs;

  return (
    <section aria-labelledby="v-title" className="space-y-5">
      <div><h2 id="v-title" className="font-mono text-xl uppercase tracking-widest text-ember-300">{t("v_title")}</h2><p className="text-signal-400">{t("v_sub")}</p></div>
      {err && <p role="alert" className="border-l-4 border-danger-500 bg-danger-500/10 p-3 text-danger-400">{t("error")}: {err}</p>}

      <div className="panel grid gap-4 md:grid-cols-[2fr_1fr_auto_auto] md:items-end">
        <label className="block"><span className="label">{t("step_device")}</span>
          <select className={field} value={dev} onChange={(e) => setDev(e.target.value)} disabled={running}>{devices.map((x) => <option key={x.id} value={x.id}>{x.id} · {x.model} · {fmtBytes(x.size_bytes)}{x.protected ? ` · ${t("v_ro")}` : ""}</option>)}</select></label>
        <label className="block"><span className="label">{t("v_cells")}</span>
          <select className={field} value={cellsN} onChange={(e) => setCellsN(+e.target.value)} disabled={running}><option value={256}>256</option><option value={1024}>1024</option><option value={4096}>4096</option></select></label>
        <label className="flex items-center gap-2 pb-2"><input type="checkbox" className="accent-orange-500" checked={hash} onChange={(e) => setHash(e.target.checked)} disabled={running} />{t("v_hash")}</label>
        {running ? <button className="btn-ghost" onClick={() => backend.call({ op: "cancel", job_id: job })}>{t("stop")}</button> : <button className="btn-primary" disabled={!dev} onClick={() => start()}>{t("v_start")}</button>}
      </div>

      <AnimatePresence>
        {(map.length > 0 || running) && (
          <motion.div initial={{ opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0 }} className="panel space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="label">{t("v_map")} · {d?.id} · {d ? fmtBytes(d.size_bytes) : ""}</div>
              {running && <div className="font-mono text-xs text-signal-400" aria-live="polite">{t("v_running")} {prog ? `${pct(prog.done, prog.total).toFixed(1)}% · ${speed.toFixed(0)} MB/s · ${fmtEta(eta)}` : ""}</div>}
            </div>
            {running && <Meter value={prog ? pct(prog.done, prog.total) : 0} label={t("progress")} />}
            <DiskMap cells={map} expected={expected} cellBytes={cellBytes} live={running} />
            <MapLegend />
          </motion.div>
        )}
      </AnimatePresence>

      {report && (
        <div className="space-y-5">
          <Verdict r={report} />
          <div className="grid gap-4 md:grid-cols-4">
            <StatCard label={t("st_zero")} value={report.zero_percent} unit=" %" tone="text-ok-400" />
            <StatCard label={t("st_other")} value={100 - report.zero_percent - pct(report.ones_bytes, report.total_bytes)} unit=" %" tone={report.all_zero ? "text-steel-200" : "text-ember-400"} />
            <StatCard label={t("st_ones")} value={pct(report.ones_bytes, report.total_bytes)} unit=" %" />
            <div className="panel"><Gauge bits={report.entropy_bits} /></div>
          </div>
          <div className="grid gap-4 lg:grid-cols-[1fr_1.2fr]">
            <div className="panel space-y-2 font-mono text-sm">
              <div className="label">{t("v_tech")}</div>
              <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-steel-300">
                <dt className="text-steel-400">{t("v_size")}</dt><dd>{report.total_bytes.toLocaleString()} B ({fmtBytes(report.total_bytes)})</dd>
                <dt className="text-steel-400">{t("v_cellsize")}</dt><dd>{fmtBytes(report.cell_bytes)} × {report.cells.length}</dd>
                <dt className="text-steel-400">{t("st_zero")}</dt><dd>{report.zero_bytes.toLocaleString()} B</dd>
                <dt className="text-steel-400">{t("st_first")}</dt><dd>{report.first_nonzero == null ? "—" : fmtOffset(report.first_nonzero)}</dd>
                <dt className="text-steel-400">{t("st_hash")}</dt><dd className="break-all text-ember-300">{report.sha256 ?? "—"}</dd>
              </dl>
              <div className="flex gap-2 pt-2">
                <button className="btn-ghost" onClick={() => { void navigator.clipboard?.writeText(JSON.stringify({ device: d?.id, model: d?.model, ...report, cells: undefined }, null, 2)); setCopied(true); setTimeout(() => setCopied(false), 1500); }}>{copied ? t("copied") : t("copy_report")}</button>
                {report.all_zero ? <Badge tone="ok">{t("v_proof")}</Badge> : <Badge tone="ember">{t("v_noproof")}</Badge>}
              </div>
            </div>
            <div className="panel space-y-3">
              <div className="label">{t("hex_title")}</div>
              <div className="flex flex-wrap gap-2" role="tablist">{report.samples.map((s, i) => <button key={i} role="tab" aria-selected={i === sample} onClick={() => setSample(i)} className={`rounded-sm border px-2 py-1 font-mono text-[11px] uppercase tracking-wider ${i === sample ? "border-ember-500 text-ember-300" : "border-carbon-500 text-steel-400"}`}>{s.label}</button>)}</div>
              {report.samples[sample] && <Hexdump sample={report.samples[sample]} />}
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
