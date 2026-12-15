import { useEffect, useMemo, useState } from "react";
import { createBackend } from "./lib/backend";
import { AppProvider, useApp, type Tab } from "./lib/state";
import { I18nProvider, useI18n, type Key } from "./lib/i18n";
import { Activity, Devices, FormatScreen, PrepareScreen, WipeScreen } from "./screens/Screens";
import { RecoverScreen } from "./screens/Recover";
import { VerifyScreen } from "./screens/Verify";
import { ModeControl } from "./components/ModeControl";
import { Notices } from "./components/Notices";
import { ElevationGate } from "./components/ElevationGate";
import { Dialog } from "./components/Dialog";
import type { Backend } from "./lib/types";

const tabs: { id: Tab; k: Key; icon: string }[] = [
  { id: "devices", k: "nav_devices", icon: "▤" }, { id: "wipe", k: "nav_wipe", icon: "✹" }, { id: "format", k: "nav_format", icon: "▦" }, { id: "prepare", k: "nav_prepare", icon: "⌗" },
  { id: "verify", k: "nav_verify", icon: "◎" }, { id: "recover", k: "nav_recover", icon: "⟲" }, { id: "activity", k: "nav_activity", icon: "≡" },
];

/** QUIT: closes the privileged helper and the whole application. Warns when something is still running. */
function QuitButton() {
  const { busy, quit, quitting } = useApp();
  const { t } = useI18n();
  const [ask, setAsk] = useState(false);
  const [err, setErr] = useState<string>();
  const doQuit = async () => { setErr(undefined); try { await quit(); } catch (e) { setErr(String(e)); } };
  return (
    <>
      <button onClick={() => setAsk(true)} disabled={quitting} className="btn-danger flex w-full items-center justify-center gap-2 !py-2 font-mono text-sm uppercase tracking-widest"><span aria-hidden>⏻</span>{t("nav_quit")}</button>
      {ask && (
        <Dialog title={t("quit_title")} onClose={() => !quitting && setAsk(false)}>
          <p className="text-steel-300">{t("quit_body")}</p>
          {busy && <p role="alert" className="border-l-4 border-danger-500 bg-danger-500/10 p-3 text-danger-400">{t("quit_running")} <span className="font-mono">{busy.label}</span>. {t("quit_cancels")}</p>}
          {err && <p role="alert" className="text-danger-400">{err}</p>}
          <div className="flex justify-end gap-3">
            <button className="btn-ghost" disabled={quitting} onClick={() => setAsk(false)}>{t("cancel")}</button>
            <button className="btn-danger" disabled={quitting} onClick={doQuit}>{quitting ? t("quit_closing") : busy ? t("quit_anyway") : t("quit_go")}</button>
          </div>
        </Dialog>
      )}
    </>
  );
}

function Shell({ initialTab }: { initialTab?: string }) {
  const { connected, nav, go, busy, closed } = useApp();
  const tab = nav.tab;
  const setTab = (x: Tab) => go(x);
  useEffect(() => { if (initialTab) go(initialTab as Tab); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const { t, lang, setLang } = useI18n();
  if (closed) return <div role="status" className="relative z-10 grid min-h-screen place-items-center font-mono text-steel-300"><div className="text-center"><div className="text-xl tracking-[.25em] text-ember-400">VOID<span className="text-steel-200">FORGE</span></div><p className="mt-3">{t("quit_done")}</p></div></div>;
  return (
    <div className="relative z-10 flex min-h-screen">
      <a href="#main" className="sr-only focus:not-sr-only focus:absolute focus:z-50 focus:bg-carbon-900 focus:p-2">{t("skip_link")}</a>
      <nav aria-label="main" className="sticky top-0 flex h-screen w-56 shrink-0 flex-col self-start overflow-y-auto border-r border-carbon-600 bg-carbon-900/90 p-4">
        <div className="mb-6"><div className="font-mono text-xl font-bold tracking-[.25em] text-ember-400">VOID<span className="text-steel-200">FORGE</span></div><div className="mt-1 text-[11px] uppercase tracking-widest text-steel-400">{t("tagline")}</div></div>
        <ul className="space-y-1">{tabs.map((x) => {
          const locked = !!busy && busy.tab !== x.id; // a process is running in another section: stay where it is
          return (
          <li key={x.id}><button onClick={() => setTab(x.id)} disabled={locked} aria-current={tab === x.id ? "page" : undefined} title={locked ? t("nav_locked_hint") : undefined}
            className={`flex w-full items-center gap-3 rounded-sm border-l-2 px-3 py-2 text-left font-mono text-sm uppercase tracking-wider ${tab === x.id ? "border-ember-500 bg-ember-500/10 text-ember-300" : locked ? "cursor-not-allowed border-transparent text-steel-500 opacity-50" : "border-transparent text-steel-300 hover:bg-carbon-700"}`}>
            <span aria-hidden>{x.icon}</span>{t(x.k)}</button></li>);
        })}</ul>
        <div role="status" aria-live="polite">{busy && <p className="mt-3 border-l-2 border-signal-500 bg-signal-500/10 p-2 text-xs text-signal-400"><i className="mr-1 inline-block h-2 w-2 animate-pulse rounded-full bg-signal-400" />{t("nav_busy")} <span className="font-mono">{busy.label}</span>. {t("nav_busy_hint")}</p>}</div>
        <div className="mt-auto space-y-3 pt-6">
          <label className="block"><span className="label">{t("lang")}</span>
            <select value={lang} onChange={(e) => setLang(e.target.value as any)} className="mt-1 w-full rounded-sm border border-carbon-500 bg-carbon-900 px-2 py-1 font-mono text-sm"><option value="es">Español</option><option value="en">English</option></select></label>
          <div className="flex items-center gap-2 text-xs text-steel-400"><i className={`h-2 w-2 rounded-full ${connected ? "bg-ok-400" : "bg-danger-500"}`} />{connected ? t("helper_ok") : t("helper_off")}</div>
          <QuitButton />
        </div>
      </nav>
      <main id="main" className="flex-1 p-8">
        <ModeControl />
        <Notices />
        <ElevationGate />
        {tab === "devices" && <Devices />}{tab === "wipe" && <WipeScreen />}{tab === "format" && <FormatScreen />}{tab === "prepare" && <PrepareScreen />}{tab === "verify" && <VerifyScreen key={`${nav.device}-${nav.auto}`} />}{tab === "recover" && <RecoverScreen key={nav.device} />}{tab === "activity" && <Activity />}
        <p className="mt-10 text-xs text-steel-400">{t("forbidden_ui")}</p>
      </main>
    </div>
  );
}

export default function App({ backend, initialTab, pollMs }: { backend?: Backend; initialTab?: string; pollMs?: number }) {
  const b = useMemo(() => backend ?? createBackend(), [backend]);
  return <I18nProvider><AppProvider backend={b} pollMs={pollMs}><Shell initialTab={initialTab} /></AppProvider></I18nProvider>;
}
