import { useI18n } from "../lib/i18n";
import type { MountedVolume } from "../lib/types";

/** What the helper did with the new volumes (shown when a format / prepare job ends). */
export function MountedSummary({ result }: { result?: any }) {
  const { t } = useI18n();
  const m: MountedVolume[] = result?.report?.mounted ?? [];
  if (!result?.report) return null;
  return m.length
    ? <ul className="font-mono text-sm text-ok-400">{m.map((v) => <li key={v.partition}>✔ {t("mounted_at")} <span className="text-steel-200">{v.mountpoint}</span> ({v.fs})</li>)}</ul>
    : <p className="text-sm text-steel-300">{t("ready_unmounted")}</p>;
}
