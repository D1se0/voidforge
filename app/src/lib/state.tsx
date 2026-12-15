import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Backend, Device, Elevation, HelperEvent, Progress } from "./types";

/** `tab` is the section that started the job: while it runs, the user stays in that section. */
export interface JobView { job: number; label: string; tab?: Tab; progress?: Progress; status?: string; result?: any }
export type Tab = "devices" | "wipe" | "format" | "prepare" | "verify" | "recover" | "activity";
export interface Notice { id: number; kind: "added" | "removed"; device: Device }
export interface Nav { tab: Tab; device?: string; auto?: boolean }
interface AppState {
  backend: Backend; devices: Device[]; mode: "real" | "dry-run" | "?"; connected: boolean; error?: string;
  refresh: () => Promise<void>; jobs: JobView[]; trackJob: (job: number, label: string, tab?: Tab) => void;
  /** The job that is running right now (null when idle). While set, `go` refuses to leave `busy.tab`. */
  busy: { job: number; label: string; tab: Tab } | null;
  /** Closes the privileged helper and then the whole application. */
  quit: () => Promise<void>; quitting: boolean; closed: boolean; platform: string;
  /** Disks the user explicitly unlocked (volumes get released by the elevated helper when the operation runs). */
  unlocked: Set<string>; unlock: (id: string) => void;
  nav: Nav; go: (tab: Tab, device?: string, auto?: boolean) => boolean;
  /** Non-null while the privileged helper is not running: the start-up dialog is shown. */
  gate: Elevation | null; elevate: (method: string, password?: string) => Promise<string | undefined>; elevating: boolean; elevation: Elevation | null;
  notices: Notice[]; dismissNotice: (id: number) => void;
  outRoot: string; switchMode: (real: boolean, password?: string) => Promise<string | undefined>; switching: boolean;
  /** Replays buffered events of a job (it may have started before its id was known) and then streams new ones. */
  onJob: (job: number, cb: (e: HelperEvent) => void) => () => void;
}
const Ctx = createContext<AppState | null>(null);
export const useApp = () => { const c = useContext(Ctx); if (!c) throw new Error("AppProvider missing"); return c; };

export function AppProvider({ backend, children, pollMs = 2500 }: { backend: Backend; children: ReactNode; pollMs?: number }) {
  const [devices, setDevices] = useState<Device[]>([]);
  const [mode, setMode] = useState<"real" | "dry-run" | "?">("?");
  const [connected, setConnected] = useState(false);
  const [error, setError] = useState<string>();
  const [jobs, setJobs] = useState<JobView[]>([]);
  const [unlocked, setUnlocked] = useState<Set<string>>(new Set());
  const [nav, setNav] = useState<Nav>({ tab: "devices" });
  const [outRoot, setOutRoot] = useState("/home/user/VoidForge");
  const [platform, setPlatform] = useState("linux");
  const [quitting, setQuitting] = useState(false);
  const [closed, setClosed] = useState(false);
  const [switching, setSwitching] = useState(false);
  const [notices, setNotices] = useState<Notice[]>([]);
  const [elevation, setElevation] = useState<Elevation | null>(null);
  const [elevating, setElevating] = useState(false);
  const known = useRef<Device[] | null>(null);
  const noticeId = useRef(0);
  const buffer = useRef(new Map<number, HelperEvent[]>());
  const subs = useRef(new Map<number, Set<(e: HelperEvent) => void>>());

  /** Applies a fresh listing: only touches state when something changed, and announces disks that came or went. */
  const apply = useCallback((list: Device[], announce: boolean) => {
    const prev = known.current;
    known.current = list;
    if (prev && announce) {
      const key = (d: Device) => `${d.id}|${d.path}|${d.serial ?? ""}`;
      const had = new Set(prev.map(key)), has = new Set(list.map(key));
      const ev: Notice[] = [
        ...list.filter((d) => !had.has(key(d))).map((device) => ({ id: ++noticeId.current, kind: "added" as const, device })),
        ...prev.filter((d) => !has.has(key(d))).map((device) => ({ id: ++noticeId.current, kind: "removed" as const, device })),
      ];
      if (ev.length) setNotices((n) => [...ev, ...n].slice(0, 5));
    }
    setDevices((old) => (JSON.stringify(old) === JSON.stringify(list) ? old : list));
    // a disk that disappeared can no longer be "unlocked"
    setUnlocked((u) => { const ids = new Set(list.map((d) => d.id)); const next = new Set([...u].filter((i) => ids.has(i))); return next.size === u.size ? u : next; });
  }, []);

  const refresh = useCallback(async () => {
    const r = await backend.call({ op: "list_devices" });
    if (r.ok) { apply(r.result.devices, true); setError(undefined); } else setError(r.error.message);
  }, [backend, apply]);

  // hot-plug: poll the helper's device list, so a disk mounted while the app is open shows up without restarting it
  useEffect(() => {
    if (!connected || switching || !pollMs) return;
    const timer = setInterval(() => { void backend.call({ op: "list_devices" }).then((r) => { if (r.ok) apply(r.result.devices, true); }).catch(() => {}); }, pollMs);
    return () => clearInterval(timer);
  }, [backend, connected, switching, pollMs, apply]);
  const dismissNotice = useCallback((id: number) => setNotices((n) => n.filter((x) => x.id !== id)), []);

  const connect = useCallback(async () => {
    try {
      const e = await backend.elevation();
      setElevation(e);
      if (!e.ready) { setConnected(false); return; }
      const h = await backend.call({ op: "hello", client: "voidforge-gui", version: 1 });
      if (h.ok) { setMode(h.result.mode); setConnected(true); known.current = null; await refresh(); } else { setConnected(false); setError(h.error.message); }
    } catch (e) {
      setConnected(false);
      if (String(e).startsWith("not_elevated")) setElevation((x) => (x ? { ...x, ready: false } : { ready: false, platform: "linux", methods: [] }));
      else setError(String(e));
    }
  }, [backend, refresh]);

  const elevate = useCallback(async (method: string, password?: string) => {
    setElevating(true);
    try { await backend.elevate(method, password); await connect(); return undefined; }
    catch (e) { return String(e); }
    finally { setElevating(false); }
  }, [backend, connect]);

  useEffect(() => {
    void connect();
    void backend.info().then((i) => { setOutRoot(i.out_root); setPlatform(i.platform); }).catch(() => {});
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

  const switchMode = useCallback(async (real: boolean, password?: string) => {
    setSwitching(true); setConnected(false);
    try { await backend.setMode(real, password); await connect(); return undefined; }
    catch (e) { await connect().catch(() => {}); return String(e); }
    finally { setSwitching(false); }
  }, [backend, connect]);

  const trackJob = useCallback((job: number, label: string, tab?: Tab) => setJobs((js) => {
    // the helper may have finished the job before its id was known here: fold in what was buffered, or it would look "running" forever
    const ev = buffer.current.get(job) ?? [];
    const done = [...ev].reverse().find((e) => e.event === "job_done") as Extract<HelperEvent, { event: "job_done" }> | undefined;
    const prog = [...ev].reverse().find((e) => e.event === "progress");
    return [{ job, label, tab, progress: prog?.data, status: done?.status, result: done?.result }, ...js.filter((j) => j.job !== job)];
  }), []);

  // a job only counts as running while the helper is there to finish it: if the helper goes away its jobs are over
  useEffect(() => {
    if (connected || switching) return;
    setJobs((js) => (js.some((j) => !j.status) ? js.map((j) => (j.status ? j : { ...j, status: "interrupted" })) : js));
  }, [connected, switching]);
  const running = connected ? jobs.find((j) => !j.status) : undefined;
  const busy = useMemo(() => (running ? { job: running.job, label: running.label, tab: (running.tab ?? "activity") as Tab } : null), [running?.job, running?.label, running?.tab]); // eslint-disable-line react-hooks/exhaustive-deps
  const busyRef = useRef(busy); busyRef.current = busy;
  // belt and braces while a job runs: if a "job_done" event was ever lost, ask the helper instead of keeping the user locked in
  // forever; and if the helper does not answer twice in a row it is gone, so its jobs are over and the lock is released
  useEffect(() => {
    if (!busy || !pollMs) return;
    let misses = 0;
    const lost = () => { if (++misses >= 2) { setConnected(false); setJobs((js) => js.map((j) => (j.status ? j : { ...j, status: "interrupted" }))); } };
    const timer = setInterval(() => {
      void backend.call({ op: "jobs" }).then((r) => {
        if (!r.ok) return lost();
        misses = 0;
        const fin = new Map<number, any>((r.result.jobs as any[]).filter((j) => j.status && j.status !== "running").map((j) => [j.id, j]));
        if (fin.size) setJobs((js) => js.map((j) => (!j.status && fin.has(j.job) ? { ...j, status: fin.get(j.job).status, result: fin.get(j.job).result } : j)));
      }).catch(lost);
    }, Math.max(pollMs * 2, 1000));
    return () => clearInterval(timer);
  }, [backend, busy?.job, pollMs]); // eslint-disable-line react-hooks/exhaustive-deps
  const unlock = useCallback((id: string) => setUnlocked((u) => new Set(u).add(id)), []);
  /** The only way to change section. While a job runs the user may move inside its section but not leave it. */
  const go = useCallback((tab: Tab, device?: string, auto?: boolean) => {
    const b = busyRef.current;
    if (b && tab !== b.tab) return false;
    setNav({ tab, device, auto });
    return true;
  }, []);
  const quit = useCallback(async () => {
    setQuitting(true);
    try { await backend.quit(); setClosed(true); } finally { setQuitting(false); }
  }, [backend]);
  const value = useMemo(() => ({ backend, devices, mode, connected, error, refresh, jobs, trackJob, busy, quit, quitting, closed, platform, unlocked, unlock, nav, go, outRoot, switchMode, switching, onJob, notices, dismissNotice, gate: elevation && !elevation.ready ? elevation : null, elevate, elevating, elevation }),
    [backend, devices, mode, connected, error, refresh, jobs, trackJob, busy, quit, quitting, closed, platform, unlocked, unlock, nav, go, outRoot, switchMode, switching, onJob, notices, dismissNotice, elevation, elevate, elevating]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
