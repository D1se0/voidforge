import { motion } from "framer-motion";
import { fmtOffset } from "../lib/anim";
import type { Sample } from "../lib/types";

/** Classic hex dump: zero bytes are dim, anything else is lit, so "all zeros" is visible at a glance. */
export function Hexdump({ sample }: { sample: Sample }) {
  const bytes = sample.hex.split(" ").filter(Boolean);
  const rows = Array.from({ length: Math.ceil(bytes.length / 16) }, (_, r) => bytes.slice(r * 16, r * 16 + 16));
  return (
    <div className="overflow-x-auto font-mono text-[12px] leading-5" role="group" aria-label={`${sample.label} ${fmtOffset(sample.offset)}`}>
      {rows.map((row, r) => (
        <motion.div key={`${sample.offset}-${r}`} initial={{ opacity: 0, x: -8 }} animate={{ opacity: 1, x: 0 }} transition={{ delay: r * 0.04 }} className="flex gap-4 whitespace-pre">
          <span className="text-steel-400">{fmtOffset(sample.offset + r * 16)}</span>
          <span>{row.map((b, i) => <span key={i} className={b === "00" ? "text-carbon-500" : "text-ember-300"}>{b} </span>)}{"   ".repeat(16 - row.length)}</span>
          <span className="text-signal-400">{sample.ascii.slice(r * 16, r * 16 + 16)}</span>
        </motion.div>
      ))}
    </div>
  );
}
