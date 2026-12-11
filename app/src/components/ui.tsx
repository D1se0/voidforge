import { motion } from "framer-motion";
import type { ReactNode } from "react";

export function Badge({ tone, children }: { tone: "danger" | "ok" | "ember" | "signal" | "muted"; children: ReactNode }) {
  const c = { danger: "border-danger-500 text-danger-400", ok: "border-ok-400/60 text-ok-400", ember: "border-ember-500 text-ember-300", signal: "border-signal-500 text-signal-400", muted: "border-carbon-500 text-steel-400" }[tone];
  return <span className={`inline-block rounded-sm border px-2 py-0.5 font-mono text-[11px] uppercase tracking-widest ${c}`}>{children}</span>;
}

export function Stepper({ steps, current }: { steps: string[]; current: number }) {
  return (
    <ol className="mb-6 flex flex-wrap gap-2" aria-label="steps">
      {steps.map((s, i) => (
        <li key={s} aria-current={i === current ? "step" : undefined}
          className={`flex items-center gap-2 border-b-2 px-2 pb-1 font-mono text-xs uppercase tracking-wider ${i === current ? "border-ember-500 text-ember-300" : i < current ? "border-ok-400/60 text-ok-400" : "border-carbon-600 text-steel-400"}`}>
          <span className="grid h-5 w-5 place-items-center rounded-sm border border-current text-[10px]">{i < current ? "✓" : i + 1}</span>{s}
        </li>
      ))}
    </ol>
  );
}

export function Meter({ value, label }: { value: number; label: string }) {
  return (
    <div role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(value)} className="h-3 w-full overflow-hidden rounded-sm bg-carbon-700">
      <motion.div className="h-full bg-gradient-to-r from-ember-600 via-ember-400 to-ember-300" animate={{ width: `${Math.min(100, value)}%` }} transition={{ type: "tween", duration: 0.25 }} />
    </div>
  );
}

export function Stat({ label, value }: { label: string; value: ReactNode }) {
  return <div><div className="label">{label}</div><div className="font-mono text-lg text-steel-200">{value}</div></div>;
}
