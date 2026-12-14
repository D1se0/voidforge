import { useEffect, useMemo } from "react";
import { createBackend } from "./lib/backend";
import { AppProvider, useApp, type Tab } from "./lib/state";
import { I18nProvider, useI18n, type Key } from "./lib/i18n";
import { Activity, Devices, FormatScreen, WipeScreen } from "./screens/Screens";
import { RecoverScreen } from "./screens/Recover";
import { VerifyScreen } from "./screens/Verify";
import { ModeControl } from "./components/ModeControl";
import { Notices } from "./components/Notices";
import { ElevationGate } from "./components/ElevationGate";
import type { Backend } from "./lib/types";

const tabs: { id: Tab; k: Key; icon: string }[] = [
  { id: "devices", k: "nav_devices", icon: "▤" }, { id: "wipe", k: "nav_wipe", icon: "✹" }, { id: "format", k: "nav_format", icon: "▦" },
  { id: "verify", k: "nav_verify", icon: "◎" }, { id: "recover", k: "nav_recover", icon: "⟲" }, { id: "activity", k: "nav_activity", icon: "≡" },
];

function Shell({ initialTab }: { initialTab?: string }) {
  const { connected, nav, go } = useApp();
  const tab = nav.tab;
  const setTab = (x: Tab) => go(x);
  useEffect(() => { if (initialTab) go(initialTab as Tab); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const { t, lang, setLang } = useI18n();
  return (
    <div className="relative z-10 flex min-h-screen">
      <a href="#main" className="sr-only focus:not-sr-only focus:absolute focus:z-50 focus:bg-carbon-900 focus:p-2">{t("skip_link")}</a>
      <nav aria-label="main" className="flex w-56 shrink-0 flex-col border-r border-carbon-600 bg-carbon-900/90 p-4">
        <div className="mb-6"><div className="font-mono text-xl font-bold tracking-[.25em] text-ember-400">VOID<span className="text-steel-200">FORGE</span></div><div className="mt-1 text-[11px] uppercase tracking-widest text-steel-400">{t("tagline")}</div></div>
        <ul className="space-y-1">{tabs.map((x) => (
          <li key={x.id}><button onClick={() => setTab(x.id)} aria-current={tab === x.id ? "page" : undefined}
            className={`flex w-full items-center gap-3 rounded-sm border-l-2 px-3 py-2 text-left font-mono text-sm uppercase tracking-wider ${tab === x.id ? "border-ember-500 bg-ember-500/10 text-ember-300" : "border-transparent text-steel-300 hover:bg-carbon-700"}`}>
            <span aria-hidden>{x.icon}</span>{t(x.k)}</button></li>))}</ul>
        <div className="mt-auto space-y-3 pt-6">
          <label className="block"><span className="label">{t("lang")}</span>
            <select value={lang} onChange={(e) => setLang(e.target.value as any)} className="mt-1 w-full rounded-sm border border-carbon-500 bg-carbon-900 px-2 py-1 font-mono text-sm"><option value="es">Español</option><option value="en">English</option></select></label>
          <div className="flex items-center gap-2 text-xs text-steel-400"><i className={`h-2 w-2 rounded-full ${connected ? "bg-ok-400" : "bg-danger-500"}`} />{connected ? t("helper_ok") : t("helper_off")}</div>
        </div>
      </nav>
      <main id="main" className="flex-1 p-8">
        <ModeControl />
        <Notices />
        <ElevationGate />
        {tab === "devices" && <Devices />}{tab === "wipe" && <WipeScreen />}{tab === "format" && <FormatScreen />}{tab === "verify" && <VerifyScreen key={`${nav.device}-${nav.auto}`} />}{tab === "recover" && <RecoverScreen key={nav.device} />}{tab === "activity" && <Activity />}
        <p className="mt-10 text-xs text-steel-400">{t("forbidden_ui")}</p>
      </main>
    </div>
  );
}

export default function App({ backend, initialTab, pollMs }: { backend?: Backend; initialTab?: string; pollMs?: number }) {
  const b = useMemo(() => backend ?? createBackend(), [backend]);
  return <I18nProvider><AppProvider backend={b} pollMs={pollMs}><Shell initialTab={initialTab} /></AppProvider></I18nProvider>;
}
