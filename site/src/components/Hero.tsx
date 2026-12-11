import { useEffect, useState } from "react";
import { motion } from "framer-motion";
import { scrambleFrame, useCountUp, useReduced } from "../lib";
import { REPO, VERSION } from "../data/content";

function Stat({ to, label, suffix = "", decimals = 0 }: { to: number; label: string; suffix?: string; decimals?: number }) {
  const { ref, text } = useCountUp(to, 1600, decimals);
  return <div><div className="mono" style={{ fontSize: 34, color: "var(--ember2)" }}><span ref={ref}>{text}</span>{suffix}</div><div className="label" style={{ marginTop: 6 }}>{label}</div></div>;
}

export default function Hero() {
  const reduced = useReduced();
  const [title, setTitle] = useState(reduced ? "VOIDFORGE" : scrambleFrame("VOIDFORGE", 0));
  useEffect(() => {
    if (reduced) return;
    let raf = 0; const t0 = performance.now();
    const tick = (t: number) => { const p = Math.min(1, (t - t0 - 300) / 1500); setTitle(scrambleFrame("VOIDFORGE", Math.max(0, p))); if (p < 1) raf = requestAnimationFrame(tick); };
    raf = requestAnimationFrame(tick); return () => cancelAnimationFrame(raf);
  }, [reduced]);
  return (
    <section id="inicio" style={{ minHeight: "100vh", display: "grid", alignItems: "center", paddingTop: 40 }} aria-label="Inicio">
      <div className="wrap">
        <motion.span className="label" initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ delay: 0.2 }}>v{VERSION} · LINUX + WINDOWS · MIT</motion.span>
        <h1 aria-label="VoidForge" style={{ font: "400 clamp(44px, 11.5vw, 170px)/0.95 var(--disp)", margin: "18px 0 10px", letterSpacing: "-0.04em", color: "var(--ink)", textShadow: "0 0 40px rgba(255,106,0,.35)" }}>{title}</h1>
        <motion.p className="lead" style={{ fontSize: "clamp(18px,2.2vw,28px)", maxWidth: "30ch", color: "var(--ember2)" }} initial={{ opacity: 0, y: 20 }} animate={{ opacity: 1, y: 0 }} transition={{ delay: 1.4, duration: 0.8 }}>
          La forja donde los discos se borran de verdad, se formatean sin sorpresas y se recuperan sin tocar el original.
        </motion.p>
        <motion.div style={{ display: "flex", gap: 14, flexWrap: "wrap", margin: "34px 0 56px" }} initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ delay: 1.8 }}>
          <a className="btn" href="#instalar">Descargar v{VERSION}</a>
          <a className="btn ghost" href="#vision">Explorar la herramienta ↓</a>
          <a className="btn ghost" href={REPO} target="_blank" rel="noreferrer">GitHub</a>
        </motion.div>
        <motion.div style={{ display: "flex", gap: 30, flexWrap: "wrap" }} initial={{ opacity: 0, y: 30 }} animate={{ opacity: 1, y: 0 }} transition={{ delay: 2.0, duration: 0.8 }}>
          <Stat to={11} label="métodos de borrado" /><Stat to={48} label="tipos de archivo por firma" /><Stat to={113} label="tests Rust en verde" /><Stat to={0} label="violaciones de accesibilidad" /><Stat to={7.2} decimals={1} suffix=" M" label="ejecuciones de fuzzing" />
        </motion.div>
      </div>
      <motion.div aria-hidden style={{ position: "absolute", bottom: 26, left: "50%", font: "11px var(--mono)", letterSpacing: ".3em", color: "var(--mute)" }} animate={{ y: [0, 8, 0] }} transition={{ repeat: Infinity, duration: 2 }}>SCROLL ▾</motion.div>
    </section>
  );
}
