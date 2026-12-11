import { motion } from "framer-motion";
import type { ReactNode } from "react";

/** Reveals title, lead and content as the section scrolls in. `n` is the big outlined sector number. */
export default function Section({ id, n, kicker, title, lead, children }: { id: string; n: string; kicker: string; title: ReactNode; lead?: ReactNode; children?: ReactNode }) {
  return (
    <section id={id} className="sec" aria-labelledby={`${id}-t`}>
      <div className="wrap">
        <motion.span className="sec-index" aria-hidden initial={{ opacity: 0, x: 80 }} whileInView={{ opacity: 1, x: 0 }} viewport={{ once: true, margin: "-20%" }} transition={{ duration: 0.9 }}>{n}</motion.span>
        <motion.div initial={{ opacity: 0, y: 30 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true, margin: "-12%" }} transition={{ duration: 0.7 }}>
          <span className="label">SECTOR {n} · {kicker}</span>
          <h2 id={`${id}-t`}>{title}</h2>
          {lead && <p className="lead">{lead}</p>}
        </motion.div>
        <motion.div initial={{ opacity: 0, y: 40 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true, margin: "-8%" }} transition={{ duration: 0.8, delay: 0.1 }}>{children}</motion.div>
      </div>
    </section>
  );
}
