import { useEffect, useRef, useState } from "react";
import { motion, useScroll, useSpring } from "framer-motion";
import { useActiveSection } from "../lib";

export const SECTIONS = [
  ["inicio", "Inicio"], ["vision", "Qué es"], ["seguridad", "Seguridad"], ["borrado", "Borrado"], ["confirmacion", "Confirmación"], ["formato", "Formato"],
  ["recuperacion", "Recuperación"], ["cli", "CLI"], ["gui", "GUI"], ["helper", "Helper / IPC"], ["calidad", "Calidad"], ["instalar", "Instalar"], ["roadmap", "Roadmap"], ["faq", "FAQ"],
] as const;

export function Cursor() {
  const ref = useRef<HTMLDivElement>(null);
  const [hot, setHot] = useState(false);
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const el = ref.current!; let x = 0, y = 0, tx = 0, ty = 0, raf = 0;
    const mv = (e: PointerEvent) => { setSeen(true); tx = e.clientX; ty = e.clientY; setHot(!!(e.target as HTMLElement).closest("a,button,input,select,summary,[data-hot]")); };
    const loop = () => { x += (tx - x) * 0.22; y += (ty - y) * 0.22; el.style.transform = `translate(${x}px,${y}px)`; raf = requestAnimationFrame(loop); };
    addEventListener("pointermove", mv); raf = requestAnimationFrame(loop);
    return () => { removeEventListener("pointermove", mv); cancelAnimationFrame(raf); };
  }, []);
  return <div ref={ref} className={`head${hot ? " hot" : ""}`} style={{ opacity: seen ? 1 : 0 }} aria-hidden />;
}

export function Dial() {
  const active = useActiveSection(SECTIONS.map((s) => s[0]));
  return (
    <nav className="dial" aria-label="Secciones">
      {SECTIONS.map(([id, label]) => <a key={id} href={`#${id}`} className={active === id ? "on" : ""} aria-current={active === id ? "true" : undefined}><i /><span>{label}</span></a>)}
    </nav>
  );
}

export function Progress() {
  const { scrollYProgress } = useScroll();
  const sx = useSpring(scrollYProgress, { stiffness: 120, damping: 24 });
  return <motion.div className="progress" style={{ scaleX: sx, width: "100%" }} aria-hidden />;
}
