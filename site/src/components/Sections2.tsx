import { useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import Section from "./Section";
import { COMMANDS, FILE_TYPES, IPC_OPS, IPC_STEPS, RECALL } from "../data/content";
import { buildCommand, useReduced } from "../lib";

const FS = [["ext4", "Linux"], ["ext3", "Linux"], ["xfs", "Linux"], ["btrfs", "Linux"], ["ntfs", "Windows"], ["exfat", "USB"], ["fat32", "Arranque/USB"], ["fat16", "Legado"], ["swap", "Linux"]];
const TPL = [
  { id: "usb-universal", table: "GPT", fs: "exFAT", note: "Pendrive que funciona en Linux, Windows y Mac." },
  { id: "linux-disk", table: "GPT", fs: "ext4", note: "Disco de datos para Linux." },
  { id: "windows-disk", table: "GPT", fs: "NTFS", note: "Disco de datos para Windows." },
  { id: "bootable-usb", table: "MBR", fs: "FAT32", note: "USB arrancable (partición activa)." },
];

export function FormatSection() {
  const [parts, setParts] = useState<{ fs: string; mb: number }[]>([{ fs: "ntfs", mb: 40 }, { fs: "ext4", mb: 60 }]);
  const total = parts.reduce((a, p) => a + p.mb, 0);
  const colors: Record<string, string> = { ext4: "#35e0d0", ext3: "#2bb5a8", xfs: "#5be584", btrfs: "#a8e05b", ntfs: "#ff6a00", exfat: "#ffb067", fat32: "#ffd04d", fat16: "#e0b84d", swap: "#8a93a3" };
  const cmd = `voidforge format --device DISK-1 --table gpt ${parts.map((p, i) => `--part ${p.fs}:${Math.max(1, Math.round(p.mb * 10))}:Part${i + 1}`).join(" ")} --yes`;
  return (
    <Section id="formato" n="05" kicker="FORMATO Y PARTICIONADO" title={<>Diseña el disco, <em>valida el plan</em></>}
      lead="Antes de tocar nada, el plan se valida: máximo 16 particiones, tamaños coherentes, sistema de ficheros compatible con el sistema operativo destino y etiquetas legales. Formato rápido por defecto; --full rellena de ceros antes.">
      <div className="grid2">
        <div className="panel"><div className="label">Constructor de particiones (ejemplo en un disco de 1000 unidades)</div>
          <div style={{ display: "flex", height: 54, margin: "16px 0", border: "1px solid var(--line)", overflow: "hidden" }} role="img" aria-label="Distribución de particiones">
            <AnimatePresence initial={false}>{parts.map((p, i) => <motion.div key={i} layout initial={{ opacity: 0, scaleX: 0 }} animate={{ opacity: 1, scaleX: 1, width: `${p.mb}%` }} exit={{ opacity: 0 }} className="mono" style={{ background: colors[p.fs], color: "#000", fontSize: 11, display: "grid", placeItems: "center", borderRight: "2px solid #000", overflow: "hidden" }}>{p.fs}</motion.div>)}</AnimatePresence>
            {total < 100 && <div style={{ flex: 1, background: "repeating-linear-gradient(45deg,#12151b,#12151b 6px,#0a0c10 6px,#0a0c10 12px)" }} />}
          </div>
          {parts.map((p, i) => <div key={i} style={{ display: "flex", gap: 8, marginBottom: 8, alignItems: "center" }}>
            <select aria-label={`Sistema de ficheros partición ${i + 1}`} value={p.fs} onChange={(e) => setParts(parts.map((q, j) => j === i ? { ...q, fs: e.target.value } : q))} style={{ width: 110 }}>{FS.map(([f]) => <option key={f}>{f}</option>)}</select>
            <input aria-label={`Tamaño partición ${i + 1}`} type="range" min={5} max={100 - (total - p.mb)} value={p.mb} onChange={(e) => setParts(parts.map((q, j) => j === i ? { ...q, mb: +e.target.value } : q))} style={{ flex: 1 }} /><span className="mono" style={{ width: 40 }}>{p.mb}%</span>
            <button className="chip" aria-label={`Quitar partición ${i + 1}`} onClick={() => setParts(parts.filter((_, j) => j !== i))}>✕</button></div>)}
          <button className="chip on" disabled={parts.length >= 16 || total >= 95} onClick={() => setParts([...parts, { fs: "exfat", mb: Math.min(10, 100 - total) }])}>+ partición</button>
          <pre className="code" style={{ marginTop: 16 }}>{cmd}</pre></div>
        <div className="panel"><div className="label">Plantillas</div>{TPL.map((t) => <div key={t.id} style={{ padding: "12px 0", borderBottom: "1px solid var(--line)" }}><code>--template {t.id}</code> <span className="chip sig">{t.table}</span> <span className="chip">{t.fs}</span><div style={{ color: "#aab2bf", marginTop: 6 }}>{t.note}</div></div>)}
          <div className="label" style={{ marginTop: 18 }}>Sistemas de ficheros</div><div style={{ display: "flex", flexWrap: "wrap", gap: 6, marginTop: 8 }}>{FS.map(([f, o]) => <span key={f} className="chip" title={o} style={{ borderColor: colors[f], color: colors[f] }}>{f}</span>)}</div>
          <p style={{ color: "#aab2bf", lineHeight: 1.6 }}>Formato: <code>--part FS:TAMAÑO_MiB|rest:ETIQUETA</code>. El último puede ser <code>rest</code> para usar lo que quede.</p></div>
      </div>
    </Section>
  );
}

export function RecoverSection() {
  const [q, setQ] = useState("");
  const [stage, setStage] = useState(0); const reduced = useReduced();
  useEffect(() => { if (reduced) { setStage(3); return; } const h = setInterval(() => setStage((s) => (s + 1) % 5), 1800); return () => clearInterval(h); }, [reduced]);
  const steps = [["1 · Imagen", "image: copia bit a bit en solo lectura"], ["2 · Rápido", "Metadatos del FS: MFT de NTFS, inodos de ext4, entradas FAT"], ["3 · Profundo", "Carving por firmas de 48 tipos sobre el espacio sin asignar"], ["4 · Puntuar", "Calidad estimada: cabecera, pie, estructura, tamaño"], ["5 · Extraer", "A una carpeta fuera del origen, con SHA-256 antes/después"]];
  const types = useMemo(() => FILE_TYPES.filter((t) => t.includes(q.toLowerCase())), [q]);
  return (
    <Section id="recuperacion" n="06" kicker="RECUPERACIÓN" title={<>Mirar sin <em>tocar</em></>}
      lead="La recuperación abre el origen en solo lectura, trabaja preferiblemente sobre una imagen y rechaza extraer a un destino que esté en el propio origen. Con --verify-source se demuestra criptográficamente que el origen no cambió.">
      <div className="panel"><div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit,minmax(170px,1fr))", gap: 10 }}>
        {steps.map(([t, d], i) => <motion.div key={t} animate={{ borderColor: stage === i ? "#ff6a00" : "#1d222b", y: stage === i ? -6 : 0 }} style={{ border: "1px solid", padding: 14, background: stage === i ? "rgba(255,106,0,.08)" : "transparent" }}><div className="mono" style={{ color: "var(--ember2)" }}>{t}</div><div style={{ fontSize: 13, color: "#aab2bf", marginTop: 6, lineHeight: 1.5 }}>{d}</div></motion.div>)}</div></div>
      <div className="grid2">
        <div className="panel"><div className="label">Tasa de recuperación medida (recall) y precisión</div>
          <div style={{ marginTop: 14 }}>{RECALL.map((r) => <div key={r.fs} style={{ marginBottom: 14 }}><div style={{ display: "flex", justifyContent: "space-between", fontSize: 13 }}><span>{r.fs}</span><span className="mono">{Math.round(r.recall * 100)}% · prec. {Math.round(r.precision * 100)}%</span></div>
            <div style={{ height: 8, background: "#12151b", marginTop: 5 }}><motion.div initial={{ width: 0 }} whileInView={{ width: `${r.recall * 100}%` }} viewport={{ once: true }} transition={{ duration: 1 }} style={{ height: "100%", background: r.recall ? "linear-gradient(90deg,var(--ember),var(--signal))" : "var(--danger)" }} /></div></div>)}</div>
          <p style={{ color: "#aab2bf", fontSize: 14, lineHeight: 1.6 }}>Un disco puesto a ceros o con TRIM no tiene nada que recuperar: el 0 % es el resultado correcto y por eso las pruebas lo verifican.</p></div>
        <div className="panel"><div className="label">48 tipos reconocidos por firma</div><input type="search" aria-label="Filtrar tipos de archivo" placeholder="filtra: jpg, pdf, sqlite…" value={q} onChange={(e) => setQ(e.target.value)} style={{ margin: "12px 0" }} />
          <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}><AnimatePresence>{types.map((t) => <motion.span layout key={t} initial={{ opacity: 0, scale: 0.6 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.6 }} className="chip on">{t}</motion.span>)}</AnimatePresence></div>
          <div className="mono" style={{ color: "var(--mute)", marginTop: 12, fontSize: 12 }}>{types.length} / {FILE_TYPES.length}</div></div>
      </div>
      <pre className="code" style={{ marginTop: 22 }}>{`voidforge image --source /dev/sdb --dest ~/VoidForge/sdb.img
voidforge recover scan --source ~/VoidForge/sdb.img --session s.json --only-deleted
voidforge recover list --session s.json
voidforge recover extract --source ~/VoidForge/sdb.img --session s.json --dest ~/VoidForge/rec --verify-source`}</pre>
    </Section>
  );
}

export function CliSection() {
  const [id, setId] = useState("wipe"); const [picked, setPicked] = useState<Record<string, string | true>>({});
  const c = COMMANDS.find((x) => x.id === id)!;
  const cmd = buildCommand(c.id, picked);
  return (
    <Section id="cli" n="07" kicker="REFERENCIA DE LA CLI" title={<>Cada comando, <em>cada flag</em></>}
      lead="Elige un comando, marca opciones y se construye la línea. Todo comando acepta --json. Sin VOIDFORGE_ALLOW_DESTRUCTIVE=1 los comandos destructivos solo simulan.">
      <div className="panel">
        <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }} role="tablist" aria-label="Comandos">{COMMANDS.map((x) => <button key={x.id} role="tab" aria-selected={x.id === id} className={`chip${x.id === id ? " on" : ""}`} onClick={() => { setId(x.id); setPicked({}); }}>{x.id}{x.destructive ? " ⚠" : ""}</button>)}</div>
        <AnimatePresence mode="wait"><motion.div key={id} initial={{ opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} transition={{ duration: 0.2 }}>
          <p style={{ fontSize: 18, margin: "18px 0 6px" }}>{c.summary}</p>{c.destructive && <span className="chip bad">destructivo · dry-run por defecto</span>}
          <pre className="code" aria-live="polite" style={{ margin: "16px 0", fontSize: 14, color: "var(--signal)" }}>$ {cmd}</pre>
          {c.flags.length > 0 && <table><thead><tr><th>Usar</th><th>Opción</th><th>Qué hace</th></tr></thead><tbody>{c.flags.map((f) => { const key = f.name.split(" ")[0]; const on = picked[key] !== undefined; return <tr key={f.name}>
            <td><input type="checkbox" aria-label={`Usar ${f.name}`} checked={on} onChange={(e) => { const n = { ...picked }; if (e.target.checked) n[key] = f.arg ? f.arg : true; else delete n[key]; setPicked(n); }} /></td>
            <td><code>{f.name}</code>{f.arg && <div className="label" style={{ marginTop: 4 }}>{f.arg}</div>}</td><td style={{ color: "#b9c0cc" }}>{f.desc}</td></tr>; })}</tbody></table>}
          <div className="label" style={{ marginTop: 16 }}>Ejemplo real</div><pre className="code">{c.example}</pre>
        </motion.div></AnimatePresence>
      </div>
      <div className="grid2"><div className="panel"><h3 style={{ marginTop: 0 }}>Variables de entorno</h3><table><tbody>
        <tr><td><code>VOIDFORGE_ALLOW_DESTRUCTIVE</code></td><td>1 = operaciones reales; si no, dry-run.</td></tr><tr><td><code>VOIDFORGE_TEST_DEVICES</code></td><td>Lista blanca de dispositivos permitidos.</td></tr><tr><td><code>VOIDFORGE_AUDIT_LOG</code></td><td>Ruta del log de auditoría.</td></tr><tr><td><code>VOIDFORGE_CERT_KEY</code></td><td>Clave HMAC de los certificados.</td></tr></tbody></table></div>
        <div className="panel"><h3 style={{ marginTop: 0 }}>Códigos de salida</h3><p style={{ color: "#b9c0cc", lineHeight: 1.7 }}><code>0</code> correcto · <code>1</code> error de uso o de validación · otro valor: fallo de ejecución. Con <code>--json</code> el error se emite como objeto JSON.</p></div></div>
    </Section>
  );
}

const SHOTS = [["01-devices-es", "Dispositivos", "Lista con protección visible: los discos de sistema aparecen bloqueados y no se pueden seleccionar."], ["03-wipe-device", "Elegir disco", "Primer paso del asistente de borrado."], ["05-wipe-review", "Revisión", "Resumen de lo que se va a destruir antes de confirmar."], ["06-wipe-confirm", "Confirmación", "Casilla, escribir el id, cuenta atrás."], ["07-wipe-running-heatmap", "Borrado en vivo", "Mapa de calor por bloque, velocidad y ETA."], ["09-recover", "Recuperación", "Archivos encontrados con calidad y filtros."], ["10-format", "Formato", "Diseñador visual de particiones."], ["12-windows-gui-real-helper", "En Windows", "La GUI real hablando con el helper elevado."], ["13-linux-pkexec-launch", "En Linux", "Arranque del helper mediante pkexec."]];
export function GuiSection() {
  const [i, setI] = useState(0); const s = SHOTS[i];
  const base = import.meta.env.BASE_URL;
  return (
    <Section id="gui" n="08" kicker="INTERFAZ GRÁFICA" title={<>Capturas <em>reales</em>, no maquetas</>}
      lead="Tauri 2 + React. Sin privilegios, con tema oscuro, ES/EN y navegación por teclado completa. Pasó axe-core (WCAG A/AA) con cero violaciones en 5 pantallas.">
      <div className="grid2" style={{ gridTemplateColumns: "minmax(0,2fr) minmax(240px,1fr)" }}>
        <div className="panel" style={{ padding: 10 }}><div className="mono" style={{ display: "flex", gap: 6, padding: "6px 8px", color: "var(--mute)", fontSize: 11 }}><i style={{ width: 9, height: 9, borderRadius: "50%", background: "#ff5f56" }} /><i style={{ width: 9, height: 9, borderRadius: "50%", background: "#ffbd2e" }} /><i style={{ width: 9, height: 9, borderRadius: "50%", background: "#27c93f" }} /> &nbsp;VoidForge — {s[1]}</div>
          <AnimatePresence mode="wait"><motion.img key={s[0]} src={`${base}shots/${s[0]}.png`} alt={`Captura: ${s[1]}`} initial={{ opacity: 0, scale: 0.97, filter: "blur(8px)" }} animate={{ opacity: 1, scale: 1, filter: "blur(0px)" }} exit={{ opacity: 0 }} transition={{ duration: 0.3 }} style={{ width: "100%", display: "block" }} loading="lazy" /></AnimatePresence></div>
        <div className="panel"><h3 style={{ marginTop: 0 }}>{s[1]}</h3><p style={{ color: "#b9c0cc", lineHeight: 1.7 }}>{s[2]}</p>
          <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>{SHOTS.map((x, k) => <button key={x[0]} className={`chip${k === i ? " on" : ""}`} onClick={() => setI(k)}>{x[1]}</button>)}</div>
          <ul style={{ color: "#aab2bf", lineHeight: 1.8, paddingLeft: 18, marginTop: 18 }}><li>Asistente de borrado de 4 pasos.</li><li>Eventos de progreso a ~4/s.</li><li>Ajustes: idioma, tema, modo simulación visible.</li><li>Nunca se ejecuta como root.</li></ul></div>
      </div>
    </Section>
  );
}

export function HelperSection() {
  const [n, setN] = useState(2); const reduced = useReduced();
  useEffect(() => { if (reduced) return; const h = setInterval(() => setN((x) => (x + 1) % IPC_STEPS.length), 2800); return () => clearInterval(h); }, [reduced]);
  return (
    <Section id="helper" n="09" kicker="HELPER E IPC" title={<>Un protocolo <em>aburrido</em> a propósito</>}
      lead="La GUI y el helper hablan JSON por líneas sobre un socket local. Esquema cerrado (deny_unknown_fields), sin campo para saltar la protección, ids en lugar de rutas, y confirmación en dos pasos impuesta en el servidor.">
      <div className="panel"><div className="label">Conversación de un borrado (simulado) · pulsa un mensaje</div>
        <div style={{ marginTop: 14 }}>{IPC_STEPS.map((s, i) => <motion.button key={i} onClick={() => setN(i)} animate={{ opacity: i <= n ? 1 : 0.28, x: i === n ? 6 : 0 }} style={{ display: "block", width: "100%", textAlign: "left", background: i === n ? "rgba(255,106,0,.08)" : "transparent", border: 0, borderLeft: `3px solid ${s.dir === "→" ? "var(--signal)" : "var(--ember)"}`, color: "var(--ink)", padding: "8px 12px", marginBottom: 6, cursor: "pointer" }}>
          <code style={{ background: "none", border: 0, color: s.dir === "→" ? "var(--signal)" : "var(--ember2)", wordBreak: "break-all" }}>{s.dir} {s.text}</code></motion.button>)}</div>
        <AnimatePresence mode="wait"><motion.p key={n} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} style={{ color: "#d3d8e0", fontSize: 17, lineHeight: 1.6, borderTop: "1px solid var(--line)", paddingTop: 14 }} aria-live="polite">{IPC_STEPS[n].note}</motion.p></AnimatePresence></div>
      <div className="grid2"><div className="panel"><h3 style={{ marginTop: 0 }}>Operaciones</h3><table><tbody>{IPC_OPS.map(([o, d]) => <tr key={o}><td><code>{o}</code></td><td style={{ color: "#aab2bf" }}>{d}</td></tr>)}</tbody></table></div>
        <div className="panel"><h3 style={{ marginTop: 0 }}>Canal y elevación</h3><ul style={{ color: "#b9c0cc", lineHeight: 1.8, paddingLeft: 18 }}><li><b>Linux:</b> socket Unix 0600 por usuario + <code>SO_PEERCRED</code>; la GUI lanza el helper con <code>pkexec</code> y le pasa el token por stdin.</li><li><b>Windows:</b> TCP loopback + token de un solo uso en un fichero que el helper lee y borra; elevación por UAC.</li><li>Límite de tasa, tope de tamaño de línea, auditoría de cada petición.</li><li><code>voidforge-helper audit-verify</code> comprueba la cadena de hashes del log.</li></ul></div></div>
    </Section>
  );
}
