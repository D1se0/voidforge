import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Backend, Device, HelperEvent, Progress } from "./types";

export interface JobView { job: number; label: string; progress?: Progress; status?: string; result?: any }
export type Tab = "devices" | "wipe" | "format" | "verify" | "recover" | "activity";
export interface Nav { tab: Tab; device?: string; auto?: boolean }
interface AppState {
  backend: Backend; devices: Device[]; mode: "real" | "dry-run" | "?"; connected: boolean; error?: string;
  refresh: () => Promise<void>; jobs: JobView[]; trackJob: (job: number, label: string) => void;
  /** Disks the user explicitly unlocked (volumes get released by the elevated helper when the operation runs). */
  unlocked: Set<string>; unlock: (id: string) => void;
  nav: Nav; go: (tab: Tab, device?: string, auto?: boolean) => void;
  outRoot: string; switchMode: (real: boolean) => Promise<string | undefined>; switching: boolean;
  /** Replays buffered events of a job (it may have started before its id was known) and then streams new ones. */
  onJob: (job: number, cb: (e: HelperEvent) => void) => () => void;
}
const Ctx = createContext<AppState | null>(null);
export const useApp = () => { const c = useContext(Ctx); if (!c) throw new Error("AppProvider missing"); return c; };

export function AppProvider({ backend, children }: { backend: Backend; children: ReactNode }) {
  const [devices, setDevices] = useState<Device[]>([]);
  const [mode, setMode] = useState<"real" | "dry-run" | "?">("?");
  const [connected, setConnected] = useState(false);
  const [error, setError] = useState<string>();
  const [jobs, setJobs] = useState<JobView[]>([]);
  const [unlocked, setUnlocked] = useState<Set<string>>(new Set());
  const [nav, setNav] = useState<Nav>({ tab: "devices" });
  const [outRoot, setOutRoot] = useState("/home/user/VoidForge");
  const [switching, setSwitching] = useState(false);
  const buffer = useRef(new Map<number, HelperEvent[]>());
  const subs = useRef(new Map<number, Set<(e: HelperEvent) => void>>());

  const refresh = useCallback(async () => {
    const r = await backend.call({ op: "list_devices" });
    if (r.ok) { setDevices(r.result.devices); setError(undefined); } else setError(r.error.message);
  }, [backend]);

  const connect = useCallback(async () => {
    try {
      const h = await backend.call({ op: "hello", client: "voidforge-gui", version: 1 });
      if (h.ok) { setMode(h.result.mode); setConnected(true); await refresh(); } else { setConnected(false); setError(h.error.message); }
    } catch (e) { setConnected(false); setError(String(e)); }
  }, [backend, refresh]);

  useEffect(() => {
    void connect();
    void backend.info().then((i) => setOutRoot(i.out_root)).catch(() => {});
    return backend.onEvent((e: HelperEvent) => {
      const b = buffer.current.get(e.job) ?? [];
      // keep the log bounded: progress of long jobs is superseded, but cell streams must stay complete
      if (b.length < 20000) b.push(e);
      buffer.current.set(e.job, b);
      subs.current.get(e.job)?.forEach((cb) => cb(e));
      setJobs((js) => js.map((j) => j.job !== e.job ? j : e.event === "progress" ? { ...j, progress: e.data } : { ...j, status: e.status, result: e.result }));
    });
  }, [backend, connect]);

  const onJob = useCallback((job: number, cb: (e: HelperEvent) => void) => {
    (buffer.current.get(job) ?? []).forEach(cb);
    const set = subs.current.get(job) ?? new Set();
    set.add(cb); subs.current.set(job, set);
    return () => { set.delete(cb); };
  }, []);

  const switchMode = useCallback(async (real: boolean) => {
    setSwitching(true); setConnected(false);
    try { await backend.setMode(real); await connect(); return undefined; }
    catch (e) { await connect().catch(() => {}); return String(e); }
    finally { setSwitching(false); }
  }, [backend, connect]);

  const trackJob = useCallback((job: number, label: string) => setJobs((js) => [{ job, label }, ...js.filter((j) => j.job !== job)]), []);
  const unlock = useCallback((id: string) => setUnlocked((u) => new Set(u).add(id)), []);
  const go = useCallback((tab: Tab, device?: string, auto?: boolean) => setNav({ tab, device, auto }), []);
  const value = useMemo(() => ({ backend, devices, mode, connected, error, refresh, jobs, trackJob, unlocked, unlock, nav, go, outRoot, switchMode, switching, onJob }),
    [backend, devices, mode, connected, error, refresh, jobs, trackJob, unlocked, unlock, nav, go, outRoot, switchMode, switching, onJob]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
