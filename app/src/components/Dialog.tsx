import { useEffect, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { motion } from "framer-motion";

/** Minimal accessible modal: focus moves in, Escape closes, Tab stays inside. */
export function Dialog({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const prev = document.activeElement as HTMLElement | null;
    ref.current?.querySelector<HTMLElement>("input,button,select")?.focus();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
      if (e.key === "Tab" && ref.current) {
        const f = [...ref.current.querySelectorAll<HTMLElement>("button:not(:disabled),input:not(:disabled),select")];
        if (!f.length) return;
        const first = f[0], last = f[f.length - 1];
        if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
        else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
      }
    };
    document.addEventListener("keydown", key);
    return () => { document.removeEventListener("keydown", key); prev?.focus(); };
  }, [onClose]);
  // rendered straight into <body>: an ancestor that creates a stacking context (e.g. the sticky sidebar) can never trap it under the page
  return createPortal(
    <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} className="fixed inset-0 z-50 grid place-items-center bg-carbon-950/80 p-4 backdrop-blur-sm">
      <motion.div ref={ref} role="dialog" aria-modal="true" aria-label={title} initial={{ scale: 0.94, y: 16 }} animate={{ scale: 1, y: 0 }} className="panel w-full max-w-lg space-y-4 shadow-forge">
        <h3 className="font-mono text-lg uppercase tracking-widest text-ember-300">{title}</h3>
        {children}
      </motion.div>
    </motion.div>,
    document.body,
  );
}
