import { useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import Section from "./Section";
import { FAQ, REPO, ROADMAP, TESTS, VERSION, type Status } from "../data/content";
import { useCountUp } from "../lib";

function Bar({ label, value, total, note }: { label: string; value: number; total: number; note?: string }) {
  const { ref, text } = useCountUp(value, 1200);
  return <div style={{ marginBottom: 14 }}><div style={{ display: "flex", justifyContent: "space-between", fontSize: 14, gap: 12 }}><span>{label}{note && <span className="label" style={{ marginLeft: 10 }}>{note}</span>}</span><span className="mono" style={{ color: "var(--ok)" }}><span ref={ref}>{text}</span>/{total}</span></div>
    <div style={{ height: 6, background: "#12151b", marginTop: 6 }}><motion.div initial={{ width: 0 }} whileInView={{ width: `${(value / total) * 100}%` }} viewport={{ once: true }} transition={{ duration: 1.1 }} style={{ height: "100%", background: "var(--ok)" }} /></div></div>;
}

export function Quality() {
  return (
    <Section id="calidad" n="10" kicker="CALIDAD Y PRUEBAS" title={<>Probado en discos <em>de verdad</em></>}
      lead="Cada fase se validó en discos reales de pruebas (un disco de 20 GiB en Linux y un VHD en una máquina Windows 11) con verificación independiente. Lo que no se pudo probar se dice abiertamente.">
      <div className="grid2"><div className="panel">{TESTS.map((t) => <Bar key={t.label} {...t} />)}</div>
        <div className="panel"><h3 style={{ marginTop: 0 }}>Más allá de los tests</h3><ul style={{ color: "#b9c0cc", lineHeight: 1.9, paddingLeft: 18 }}><li><b>Fuzzing</b> con cargo-fuzz de los analizadores (7,2 M de ejecuciones sin fallos).</li><li><b>Auditoría de dependencias</b> con cargo-audit/deny.</li><li><b>Verificación independiente</b>: <code>cmp</code> contra ceros (Linux) y SHA-256 de disco completo (Windows).</li><li><b>Accesibilidad</b>: axe-core, contraste y navegación por teclado.</li></ul>
          <h3>Pendiente de hardware real</h3><p style={{ color: "#b9c0cc", lineHeight: 1.7 }}>ATA Secure Erase, NVMe Sanitize/Format y TRIM no se pueden validar en discos virtuales: están implementados y marcados como <span className="chip bad">requiere hardware real</span>.</p></div></div>
    </Section>
  );
}

export function Install() {
  const [os, setOs] = useState<"linux" | "windows">("linux");
  const rel = `${REPO}/releases/latest`;
  const steps = {
    linux: [["Descarga", `voidforge_${VERSION}_amd64.deb desde la release`], ["Instala", `sudo apt install ./voidforge_${VERSION}_amd64.deb`], ["Abre", "voidforge-gui (menú de aplicaciones). Pedirá autorización de administrador para el helper."], ["CLI", "voidforge list"], ["Desinstala", "sudo apt remove voidforge"]],
    windows: [["Descarga", `VoidForge_${VERSION}_x64-setup.exe desde la release`], ["Instala", "Doble clic (pide permisos de administrador). Silencioso: VoidForge_…-setup.exe /S"], ["Abre", "Menú Inicio → VoidForge. Aceptará el aviso de UAC para el helper."], ["CLI", "C:\\Program Files\\VoidForge\\voidforge.exe list"], ["Desinstala", "Aplicaciones → VoidForge → Desinstalar (conserva los logs de auditoría)"]],
  }[os];
  return (
    <Section id="instalar" n="11" kicker="DESCARGA E INSTALACIÓN" title={<>Un instalador, <em>todo dentro</em></>}
      lead="Los paquetes son autocontenidos: incluyen GUI, CLI, helper y documentación. Compruebe siempre los SHA256SUMS de la release; los instaladores aún no están firmados.">
      <div className="panel"><div style={{ display: "flex", gap: 8 }}>{(["linux", "windows"] as const).map((o) => <button key={o} className={`chip${os === o ? " on" : ""}`} onClick={() => setOs(o)}>{o === "linux" ? "Linux (.deb)" : "Windows (setup.exe)"}</button>)}<a className="btn" style={{ marginLeft: "auto" }} href={rel} target="_blank" rel="noreferrer">Última release →</a></div>
        <AnimatePresence mode="wait"><motion.ol key={os} initial={{ opacity: 0, x: 20 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0 }} style={{ listStyle: "none", padding: 0, margin: "20px 0 0" }}>{steps.map(([t, d], i) => <li key={t} style={{ display: "flex", gap: 14, padding: "12px 0", borderBottom: "1px solid var(--line)" }}><span className="mono" style={{ color: "var(--ember)", width: 28 }}>{String(i + 1).padStart(2, "0")}</span><b style={{ width: 90 }}>{t}</b><code style={{ background: "none", border: 0, wordBreak: "break-all" }}>{d}</code></li>)}</motion.ol></AnimatePresence></div>
      <div className="grid2"><div className="panel"><h3 style={{ marginTop: 0 }}>Tu primer borrado seguro</h3><pre className="code">{`# 1. Mira los discos (los de sistema salen bloqueados)
voidforge list
# 2. Simula (sin VOIDFORGE_ALLOW_DESTRUCTIVE no escribe nada)
voidforge wipe --device DISK-2 --method nist-clear --verify last --cert cert.json
# 3. Cuando estés seguro, en real:
VOIDFORGE_ALLOW_DESTRUCTIVE=1 voidforge wipe --device DISK-2 --method nist-clear --verify last --cert cert.json --cert-pdf
# 4. Verifica el certificado
voidforge cert-verify cert.json`}</pre></div>
        <div className="panel"><h3 style={{ marginTop: 0 }}>Dónde queda todo</h3><ul style={{ color: "#b9c0cc", lineHeight: 1.9, paddingLeft: 18 }}><li>Certificados y recuperados: <code>~/VoidForge</code></li><li>Auditoría: <code>/var/log/voidforge</code> · <code>%ProgramData%\VoidForge</code></li><li>Nada más: sin servicios residentes ni tareas programadas.</li></ul></div></div>
    </Section>
  );
}

const ST: Record<Status, [string, string]> = { done: ["Hecho", "ok"], next: ["Próximo", "on"], research: ["En investigación", "sig"], later: ["Más adelante", ""] };
export function Roadmap() {
  const [f, setF] = useState<Status | "all">("all");
  const items = ROADMAP.filter((r) => f === "all" || r.status === f);
  return (
    <Section id="roadmap" n="12" kicker="HOJA DE RUTA" title={<>Lo que <em>viene</em></>} lead="Esta sección se actualiza con cada versión: así puedes seguir cómo evoluciona la herramienta.">
      <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginBottom: 20 }}><button className={`chip${f === "all" ? " on" : ""}`} onClick={() => setF("all")}>todo</button>{(Object.keys(ST) as Status[]).map((s) => <button key={s} className={`chip${f === s ? " on" : ""}`} onClick={() => setF(s)}>{ST[s][0]}</button>)}</div>
      <div style={{ position: "relative", paddingLeft: 28, borderLeft: "2px solid var(--line)" }}><AnimatePresence>{items.map((r, i) => <motion.article layout key={r.title} className="panel" initial={{ opacity: 0, x: -30 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0 }} transition={{ delay: i * 0.04 }} style={{ marginBottom: 16 }} whileHover={{ x: 8 }}>
        <i style={{ position: "absolute", left: -37, marginTop: 8, width: 14, height: 14, borderRadius: "50%", background: r.status === "done" ? "var(--ok)" : "var(--ember)", boxShadow: "0 0 12px currentColor" }} />
        <span className={`chip ${ST[r.status][1]}`}>{ST[r.status][0]}</span> <span className="chip">{r.tag}</span><h3 style={{ margin: "12px 0 6px" }}>{r.title}</h3><p style={{ margin: 0, color: "#aab2bf", lineHeight: 1.6 }}>{r.body}</p></motion.article>)}</AnimatePresence></div>
    </Section>
  );
}

export function Faq() {
  const [open, setOpen] = useState<number | null>(0);
  return (
    <Section id="faq" n="13" kicker="PREGUNTAS FRECUENTES" title={<>Dudas <em>razonables</em></>}>
      <div>{FAQ.map(([q, a], i) => <div key={q} style={{ borderBottom: "1px solid var(--line)" }}><button aria-expanded={open === i} onClick={() => setOpen(open === i ? null : i)} style={{ all: "unset", cursor: "pointer", display: "flex", justifyContent: "space-between", width: "100%", padding: "20px 0", fontSize: 20, boxSizing: "border-box" }}><span>{q}</span><motion.span animate={{ rotate: open === i ? 45 : 0 }} style={{ color: "var(--ember)", fontSize: 26 }}>+</motion.span></button>
        <AnimatePresence initial={false}>{open === i && <motion.div initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} style={{ overflow: "hidden" }}><p style={{ color: "#b9c0cc", lineHeight: 1.7, margin: "0 0 20px", maxWidth: "70ch" }}>{a}</p></motion.div>}</AnimatePresence></div>)}</div>
      <footer style={{ margin: "90px 0 40px", color: "var(--mute)", font: "12px var(--mono)", letterSpacing: ".1em" }}>VOIDFORGE v{VERSION} · MIT · <a href={REPO}>código fuente</a> · Úsalo solo sobre discos que te pertenezcan.</footer>
    </Section>
  );
}
