import { useEffect, useState } from "react";
import { useI18n } from "../lib/i18n";
import { phraseMatches } from "../lib/format";
import type { Device } from "../lib/types";

/** Multi-step confirmation: summary (above) → checkbox → typed id / serial tail → cancellable countdown (also enforced by the helper). */
export function ConfirmGate({ device, delaySecs, mode, onConfirm, onCancel }: { device: Device; delaySecs: number; mode: string; onConfirm: (typed: string) => void; onCancel: () => void }) {
  const { t } = useI18n();
  const [ack, setAck] = useState(false);
  const [typed, setTyped] = useState("");
  const [left, setLeft] = useState<number | null>(null);
  const ready = ack && phraseMatches(typed, device.id, device.serial);

  useEffect(() => {
    if (left === null) return;
    if (left <= 0) { onConfirm(typed); return; }
    const h = setTimeout(() => setLeft(left - 1), 1000);
    return () => clearTimeout(h);
  }, [left]); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <div className="space-y-4">
      <p role="alert" className="border-l-4 border-danger-500 bg-danger-500/10 p-3 text-danger-400">{t("irreversible")}{mode === "dry-run" ? ` (${t("mode_dry")})` : ""}</p>
      <label className="flex items-start gap-3">
        <input type="checkbox" className="mt-1 h-4 w-4 accent-orange-500" checked={ack} disabled={left !== null} onChange={(e) => setAck(e.target.checked)} />
        <span>{t("ack")}</span>
      </label>
      <label className="block">
        <span className="label">{t("type_label")}</span>
        <input value={typed} disabled={left !== null} onChange={(e) => setTyped(e.target.value)} autoComplete="off" spellCheck={false}
          placeholder={device.id} aria-label={t("type_label")}
          className="mt-1 w-full rounded-sm border border-carbon-500 bg-carbon-900 px-3 py-2 font-mono text-steel-200 focus:border-ember-500" />
      </label>
      {left === null ? (
        <div className="flex gap-3">
          <button className="btn-ghost" onClick={onCancel}>{t("cancel")}</button>
          <button className="btn-danger" disabled={!ready} onClick={() => setLeft(Math.max(1, delaySecs))}>{t("start")}</button>
        </div>
      ) : (
        <div className="flex items-center gap-4" aria-live="assertive">
          <span className="font-mono text-4xl text-danger-400">{left}</span>
          <span className="label">{t("countdown")}…</span>
          <button className="btn-ghost" onClick={() => setLeft(null)}>{t("countdown_cancel")}</button>
        </div>
      )}
    </div>
  );
}
