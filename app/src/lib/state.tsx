import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import type { Backend, Device, HelperEvent, Progress } from "./types";

export interface JobView { job: number; label: string; progress?: Progress; status?: string; result?: any }
interface AppState {
  backend: Backend; devices: Device[]; mode: "real" | "dry-run" | "?"; connected: boolean; error?: string;
  refresh: () => Promise<void>; jobs: JobView[]; trackJob: (job: number, label: string) => void;
}
const Ctx = createContext<AppState | null>(null);
export const useApp = () => { const c = useContext(Ctx); if (!c) throw new Error("AppProvider missing"); return c; };

export function AppProvider({ backend, children }: { backend: Backend; children: ReactNode }) {
  const [devices, setDevices] = useState<Device[]>([]);
  const [mode, setMode] = useState<"real" | "dry-run" | "?">("?");
  const [connected, setConnected] = useState(false);
  const [error, setError] = useState<string>();
  const [jobs, setJobs] = useState<JobView[]>([]);

  const refresh = useCallback(async () => {
    const r = await backend.call({ op: "list_devices" });
    if (r.ok) { setDevices(r.result.devices); setError(undefined); } else setError(r.error.message);
  }, [backend]);

  useEffect(() => {
    (async () => {
      try {
        const h = await backend.call({ op: "hello", client: "voidforge-gui", version: 1 });
        if (h.ok) { setMode(h.result.mode); setConnected(true); await refresh(); } else setError(h.error.message);
      } catch (e) { setError(String(e)); }
    })();
    return backend.onEvent((e: HelperEvent) =>
      setJobs((js) => js.map((j) => j.job !== e.job ? j : e.event === "progress" ? { ...j, progress: e.data } : { ...j, status: e.status, result: e.result })));
  }, [backend, refresh]);

  const trackJob = useCallback((job: number, label: string) => setJobs((js) => [{ job, label }, ...js.filter((j) => j.job !== job)]), []);
  const value = useMemo(() => ({ backend, devices, mode, connected, error, refresh, jobs, trackJob }), [backend, devices, mode, connected, error, refresh, jobs, trackJob]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
