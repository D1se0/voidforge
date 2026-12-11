import { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import Section from "./Section";
import { METHODS, RINGS } from "../data/content";
import { passColor, useReduced } from "../lib";

const PIECES = [
  { k: "voidforge", t: "CLI", d: "El motor completo en terminal: wipe, format, image, recover, hw-erase, shred, free-space, cert-verify. Salida JSON para automatizar.", c: "var(--signal)" },
  { k: "voidforge-helper", t: "Helper privilegiado", d: "La única pieza que toca discos. Servidor local con esquema estricto, confirmación en dos pasos y auditoría encadenada.", c: "var(--ember)" },
  { k: "voidforge-gui", t: "GUI (Tauri 2)", d: "Interfaz sin privilegios: asistente, mapa de calor en vivo, recuperación, ES/EN y accesibilidad WCAG A/AA.", c: "var(--ok)" },
];

function ArchFlow() {
  const nodes = ["GUI React", "Relay Tauri", "Helper (root/admin)", "Motor Rust", "Disco"];
  return (
    <div className="panel" style={{ marginTop: 36 }} role="img" aria-label="Flujo: GUI, relay Tauri, helper privilegiado, motor Rust, disco">
      <div className="label" style={{ marginBottom: 18 }}>ARQUITECTURA · los paquetes viajan de la GUI al disco</div>
      <div style={{ display: "flex", alignItems: "center", flexWrap: "wrap", gap: 0, rowGap: 22 }}>
        {nodes.map((n, i) => (
          <div key={n} style={{ display: "flex", alignItems: "center", flex: i < nodes.length - 1 ? "1 1 140px" : "0 0 auto" }}>
            <motion.div whileHover={{ scale: 1.06 }} className="mono" style={{ border: `1px solid ${i === 2 ? "var(--ember)" : "var(--line)"}`, padding: "12px 14px", fontSize: 12, background: i === 2 ? "rgba(255,106,0,.1)" : "#0a0c10", whiteSpace: "nowrap" }}>{n}</motion.div>
            {i < nodes.length - 1 && (
              <div style={{ position: "relative", flex: 1, height: 2, background: "var(--line)", minWidth: 24, margin: "0 6px" }}>
                <motion.i style={{ position: "absolute", top: -3, width: 8, height: 8, borderRadius: "50%", background: i === 1 ? "var(--ember)" : "var(--signal)", boxShadow: "0 0 10px currentColor" }} animate={{ left: ["0%", "92%"] }} transition={{ repeat: Infinity, duration: 1.6, delay: i * 0.35, ease: "linear" }} />
              </div>
            )}
          </div>
        ))}
      </div>
      <p className="mono" style={{ fontSize: 12, color: "var(--mute)", marginTop: 20 }}>Frontera de privilegios: todo lo que está a la izquierda del helper corre como tu usuario normal.</p>
    </div>
  );
}

export function Vision() {
  return (
    <Section id="vision" n="01" kicker="VISIÓN GENERAL" title={<>Tres piezas, <em>un solo motor</em></>}
      lead="VoidForge es una suite para Linux y Windows que borra discos de forma segura, los formatea y particiona, y recupera datos borrados. Está escrita en Rust y diseñada alrededor de una idea: que sea imposible destruir lo que no querías destruir.">
      <div className="grid2">
        {PIECES.map((p, i) => (
          <motion.article key={p.k} className="panel" whileHover={{ y: -8, rotate: -0.4 }} initial={{ opacity: 0, y: 40 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true }} transition={{ delay: i * 0.12 }}>
            <span className="chip" style={{ color: p.c, borderColor: p.c }}>{p.k}</span>
            <h3 style={{ margin: "16px 0 8px", fontSize: 24 }}>{p.t}</h3><p style={{ color: "#aab2bf", lineHeight: 1.6, margin: 0 }}>{p.d}</p>
          </motion.article>
        ))}
      </div>
      <ArchFlow />
      <div className="grid2">
        <div className="panel"><h3 style={{ marginTop: 0 }}>Qué hace</h3><ul style={{ lineHeight: 1.9, color: "#b9c0cc", paddingLeft: 18 }}>
          <li><b>Borrado seguro</b> con 11 métodos, verificación por lectura, reanudación y certificado.</li><li><b>Formato y particionado</b> GPT/MBR con ext4, xfs, btrfs, NTFS, exFAT, FAT32…</li><li><b>Recuperación</b> en solo lectura: sistemas de ficheros + carving por firmas de 48 tipos.</li><li><b>Auditoría</b> inmutable y certificados verificables.</li></ul></div>
        <div className="panel"><h3 style={{ marginTop: 0 }}>Qué NO hace</h3><ul style={{ lineHeight: 1.9, color: "#b9c0cc", paddingLeft: 18 }}>
          <li>No borra el disco del sistema (salvo CLI con flag explícito).</li><li>No garantiza destruir todas las celdas de un SSD solo con sobrescritura.</li><li>No recupera datos tras TRIM ni sobre discos puestos a ceros.</li><li>No ejecuta nada destructivo sin <code>VOIDFORGE_ALLOW_DESTRUCTIVE=1</code>.</li></ul></div>
      </div>
    </Section>
  );
}

export function Safety() {
  const [i, setI] = useState(2);
  const r = RINGS[i];
  return (
    <Section id="seguridad" n="02" kicker="MODELO DE SEGURIDAD" title={<>Seis anillos antes de <em>un solo byte</em></>}
      lead="Cada operación destructiva atraviesa seis capas independientes. Pulsa un anillo para ver qué garantiza. Si una capa falla, las otras siguen protegiendo.">
      <div className="grid2" style={{ alignItems: "center" }}>
        <div style={{ display: "grid", placeItems: "center" }}>
          <svg viewBox="-110 -110 220 220" width="100%" style={{ maxWidth: 440 }} role="group" aria-label="Anillos de seguridad">
            {RINGS.map((ring, k) => {
              const rad = 100 - k * 15; const on = k === i;
              return <motion.circle key={ring.name} cx="0" cy="0" r={rad} fill="none" stroke={on ? "var(--ember)" : "#2a313c"} strokeWidth={on ? 7 : 4} strokeDasharray={k % 2 ? "6 4" : "none"} tabIndex={0} role="button" aria-label={ring.name} aria-pressed={on} style={{ cursor: "pointer", outline: "none" }}
                animate={{ rotate: k % 2 ? 360 : -360 }} transition={{ repeat: Infinity, duration: 40 + k * 12, ease: "linear" }} onClick={() => setI(k)} onFocus={() => setI(k)} onMouseEnter={() => setI(k)} whileHover={{ strokeWidth: 8 }} />;
            })}
            <circle r="16" fill="#0c0e13" stroke="var(--signal)" /><text textAnchor="middle" y="4" fontSize="9" fill="var(--signal)" fontFamily="var(--mono)">DISCO</text>
          </svg>
        </div>
        <div className="panel" style={{ minHeight: 260 }} aria-live="polite">
          <AnimatePresence mode="wait"><motion.div key={i} initial={{ opacity: 0, x: 24 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: -24 }} transition={{ duration: 0.25 }}>
            <span className="label">ANILLO {i + 1} DE 6</span><h3 style={{ fontSize: 28, margin: "10px 0" }}>{r.name}</h3><p style={{ color: "#b9c0cc", lineHeight: 1.7, fontSize: 17 }}>{r.body}</p>
          </motion.div></AnimatePresence>
          <div style={{ display: "flex", gap: 6, marginTop: 18, flexWrap: "wrap" }}>{RINGS.map((x, k) => <button key={x.name} className={`chip${k === i ? " on" : ""}`} onClick={() => setI(k)}>{k + 1}</button>)}</div>
        </div>
      </div>
    </Section>
  );
}

const COLS = 48, ROWS = 10;
export function WipeLab() {
  const [id, setId] = useState("dod"); const [size, setSize] = useState(500); const [speed, setSpeed] = useState(400); const [verify, setVerify] = useState(true);
  const m = METHODS.find((x) => x.id === id)!; const reduced = useReduced();
  const [tick, setTick] = useState(0);
  const total = m.passes * COLS;
  useEffect(() => { setTick(0); if (reduced) { setTick(total); return; } const step = Math.max(1, Math.round(m.passes / 6)); const h = setInterval(() => setTick((t) => (t >= total + 18 ? 0 : t + step)), 70); return () => clearInterval(h); }, [id, total, reduced, m.passes]);
  const pass = Math.min(m.passes, Math.floor(tick / COLS) + 1); const col = tick % COLS;
  const cells = useMemo(() => Array.from({ length: ROWS * COLS }, (_, i) => i % COLS), []);
  const mins = ((size * 1024) / speed) * (m.passes + (verify ? 1 : 0)) / 60;
  const fmt = (x: number) => (x >= 120 ? `${(x / 60).toFixed(1)} h` : `${x.toFixed(1)} min`);
  return (
    <Section id="borrado" n="03" kicker="BORRADO SEGURO" title={<>Sobrescribir, <em>verificar</em>, certificar</>}
      lead="El motor escribe por bloques con E/S directa (O_DIRECT / NO_BUFFERING), muestra progreso y velocidad, guarda un checkpoint para reanudar y relee el disco para comprobar lo escrito. Elige un método y míralo trabajar.">
      <div className="panel">
        <div style={{ display: "flex", flexWrap: "wrap", gap: 8, marginBottom: 20 }} role="tablist" aria-label="Métodos de borrado">
          {METHODS.map((x) => <button key={x.id} role="tab" aria-selected={x.id === id} className={`chip${x.id === id ? " on" : ""}`} onClick={() => setId(x.id)}>{x.id}</button>)}
        </div>
        <div style={{ display: "grid", gridTemplateColumns: `repeat(${COLS}, 1fr)`, gap: 2 }} role="img" aria-label={`Simulación del método ${id}: pasada ${pass} de ${m.passes}`}>
          {cells.map((c, i) => {
            const p = Math.floor(tick / COLS); const done = c < col ? p + 1 : p; const lastPat = m.patterns[Math.min(m.passes, Math.max(0, done)) - 1];
            const bg = done <= 0 ? "#151921" : lastPat === "RND" ? `hsl(${(i * 37 + tick * 11) % 360} 80% 55%)` : lastPat === "00" ? "#2a1a0f" : lastPat === "FF" ? "#ffd9b0" : passColor(done, m.passes);
            return <span key={i} style={{ aspectRatio: "1", background: bg, transition: "background .15s" }} />;
          })}
        </div>
        <div style={{ display: "flex", gap: 22, flexWrap: "wrap", marginTop: 18, alignItems: "center" }}>
          <span className="chip sig">pasada {pass}/{m.passes}</span><span className="chip">patrón 0x{m.patterns[pass - 1] ?? "00"}</span>
          <span className={`chip ${m.ssd ? "ok" : "bad"}`}>{m.ssd ? "adecuado para SSD (Clear)" : "no aporta nada extra en SSD"}</span>
        </div>
        <p style={{ color: "#aab2bf", lineHeight: 1.6 }}>{m.desc}</p>
      </div>
      <div className="grid2">
        <div className="panel"><h3 style={{ marginTop: 0 }}>Calculadora de tiempo</h3>
          <label className="label" htmlFor="sz">Tamaño: {size} GiB</label><input id="sz" type="range" min={8} max={4000} value={size} onChange={(e) => setSize(+e.target.value)} style={{ width: "100%" }} />
          <label className="label" htmlFor="sp" style={{ display: "block", marginTop: 14 }}>Velocidad: {speed} MB/s</label><input id="sp" type="range" min={50} max={2000} step={10} value={speed} onChange={(e) => setSpeed(+e.target.value)} style={{ width: "100%" }} />
          <label style={{ display: "flex", gap: 8, marginTop: 14, alignItems: "center" }}><input type="checkbox" checked={verify} onChange={(e) => setVerify(e.target.checked)} /> incluir verificación (una lectura completa)</label>
          <div className="mono" style={{ fontSize: 40, color: "var(--ember2)", marginTop: 16 }} aria-live="polite">{fmt(mins)}</div>
          <div className="label">{m.passes} pasada(s){verify ? " + verificación" : ""} · sin contar pausas</div></div>
        <div className="panel"><h3 style={{ marginTop: 0 }}>Opciones que importan</h3>
          <dl style={{ margin: 0, lineHeight: 1.7, color: "#b9c0cc" }}>
            <dt><code>--verify last|every|sample:N</code></dt><dd style={{ margin: "0 0 10px" }}>Relee y compara con lo escrito: la última pasada, todas o N muestras aleatorias.</dd>
            <dt><code>--checkpoint / --resume</code></dt><dd style={{ margin: "0 0 10px" }}>Retoma un borrado interrumpido sin empezar de cero; se valida que es el mismo disco.</dd>
            <dt><code>--release</code></dt><dd style={{ margin: "0 0 10px" }}>Desmonta volúmenes montables antes de borrar. Nunca en discos de sistema.</dd>
            <dt><code>--cert / --cert-pdf</code></dt><dd style={{ margin: 0 }}>Certificado JSON (+PDF) con huella del disco, método, hashes y HMAC; verificable con <code>cert-verify</code>.</dd></dl></div>
      </div>
      <div className="panel" style={{ marginTop: 22, borderColor: "rgba(255,77,94,.4)" }}><b style={{ color: "var(--danger)" }}>Sobre los SSD/NVMe:</b> el nivelado de desgaste y el sobreaprovisionamiento hacen que sobrescribir no garantice borrar todas las celdas. Los métodos de varias pasadas no añaden seguridad real ahí: usa <code>hw-caps</code> para ver si el disco soporta TRIM, ATA Secure Erase o NVMe Sanitize y <code>hw-erase</code> para usarlos (pendiente de validar en hardware real).</div>
    </Section>
  );
}

export function ConfirmDemo() {
  const disk = { id: "DISK-7", serial: "XK92-77F3Q" };
  const [ack, setAck] = useState(false); const [typed, setTyped] = useState(""); const [left, setLeft] = useState<number | null>(null); const [done, setDone] = useState(false);
  const ok = ack && [disk.id, disk.serial.slice(-4)].includes(typed.trim().toUpperCase());
  const t = useRef<number | undefined>(undefined);
  useEffect(() => { if (left === null) return; if (left <= 0) { setDone(true); setLeft(null); return; } t.current = window.setTimeout(() => setLeft(left - 1), 900); return () => clearTimeout(t.current); }, [left]);
  const reset = () => { setAck(false); setTyped(""); setLeft(null); setDone(false); };
  return (
    <Section id="confirmacion" n="04" kicker="CONFIRMACIÓN MULTIPASO" title={<>Cuatro barreras <em>humanas</em></>}
      lead="La GUI nunca ejecuta de golpe. Pruébalo: este es el mismo flujo real, contra un disco ficticio. El helper lo vuelve a exigir en el servidor, así que un cliente modificado tampoco puede saltárselo.">
      <div className="grid2">
        <div className="panel">
          <div className="label">DISCO ficticio · {disk.id} · serie …{disk.serial.slice(-4)}</div>
          <ol style={{ lineHeight: 1.8, color: "#b9c0cc", paddingLeft: 18 }}><li className="mono" style={{ color: "var(--ok)" }}>✓ Resumen de lo que ocurrirá</li><li style={{ color: ack ? "var(--ok)" : undefined }}>{ack ? "✓" : "○"} Casilla de comprensión</li><li style={{ color: ok ? "var(--ok)" : undefined }}>{ok ? "✓" : "○"} Escribir <code>{disk.id}</code> o <code>{disk.serial.slice(-4)}</code></li><li>○ Cuenta atrás cancelable</li></ol>
          <label style={{ display: "flex", gap: 10, alignItems: "center", margin: "10px 0" }}><input type="checkbox" checked={ack} disabled={left !== null || done} onChange={(e) => setAck(e.target.checked)} /> Entiendo que se destruirán todos los datos</label>
          <input type="text" aria-label="Escribe el id del disco o los últimos 4 del serial" placeholder={disk.id} value={typed} disabled={left !== null || done} onChange={(e) => setTyped(e.target.value)} autoComplete="off" />
          <div style={{ display: "flex", gap: 10, marginTop: 14, alignItems: "center", minHeight: 50 }}>
            {left === null && !done && <button className="btn" disabled={!ok} style={{ opacity: ok ? 1 : 0.35 }} onClick={() => setLeft(3)}>Iniciar (simulado)</button>}
            {left !== null && <><span className="mono" style={{ fontSize: 44, color: "var(--danger)" }} aria-live="assertive">{left}</span><button className="btn ghost" onClick={reset}>Cancelar cuenta atrás</button></>}
            {done && <><span className="chip ok">SIMULACIÓN COMPLETADA — no se escribió nada</span><button className="btn ghost" onClick={reset}>Reiniciar</button></>}
          </div>
        </div>
        <div className="panel"><h3 style={{ marginTop: 0 }}>Lo que pasa detrás</h3>
          <ul style={{ lineHeight: 1.9, color: "#b9c0cc", paddingLeft: 18 }}>
            <li><code>prepare</code> devuelve un <code>confirm_id</code> aleatorio de un solo uso (caduca a los 120 s).</li><li>El helper impone un <b>retardo mínimo</b>: <code>execute</code> antes de tiempo da <code>too_early</code>.</li><li>Una frase incorrecta <b>quema</b> el token.</li><li>Entre <code>prepare</code> y <code>execute</code> se compara la huella del disco (ruta, tamaño, serie, modelo): si cambió, <code>device_changed</code>.</li><li>El Guard se vuelve a pasar justo antes de escribir.</li></ul></div>
      </div>
    </Section>
  );
}
