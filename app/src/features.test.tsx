Object.defineProperty(navigator, "language", { value: "es-ES", configurable: true });
import { describe, expect, it, beforeAll, vi } from "vitest";
vi.setConfig({ testTimeout: 30000 });
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import App from "./App";
import { createMock, dirtyMap } from "./lib/mock";
import { appendCells } from "./lib/anim";
import { applyFilters, buildTree, chunkIds, dirOf, looksLikeText, b64ToBytes } from "./lib/recover";
import type { FoundFile, HelperEvent } from "./lib/types";

beforeAll(() => {
  (globalThis as any).ResizeObserver = class { observe() {} disconnect() {} unobserve() {} };
  HTMLCanvasElement.prototype.getContext = (() => new Proxy({}, { get: () => () => ({ addColorStop() {} }), set: () => true })) as any;
});

const ff = (o: Partial<FoundFile>): FoundFile => ({ id: 1, name: "a.jpg", path: "/Fotos/a.jpg", kind: "jpg", size: 10, quality: 90, deleted: true, origin: "Fs", ...o });

describe("recovery helpers", () => {
  it("builds a folder tree with counts and puts carved files under a virtual folder by type", () => {
    const t = buildTree([ff({ id: 1 }), ff({ id: 2, path: "/Fotos/Viaje/b.jpg" }), ff({ id: 3, path: "", origin: "Carve", kind: "pdf" })]);
    expect(t.count).toBe(3);
    expect(t.kids.get("Fotos")!.count).toBe(2);
    expect(t.kids.get("Fotos")!.kids.get("Viaje")!.count).toBe(1);
    expect(t.kids.get("⟨carving⟩")!.kids.get("PDF")!.count).toBe(1);
    expect(dirOf(ff({ path: "/x/y/z.txt" }))).toEqual(["x", "y"]);
  });
  it("filters by text, type, deleted, quality and folder", () => {
    const files = [ff({ id: 1 }), ff({ id: 2, name: "doc.pdf", kind: "pdf", path: "/Docs/doc.pdf", quality: 40 }), ff({ id: 3, name: "c.jpg", deleted: false, path: "/Fotos/Viaje/c.jpg" })];
    const base = { q: "", kinds: new Set<string>(), onlyDeleted: false, minQuality: 0, folder: "" };
    expect(applyFilters(files, base)).toHaveLength(3);
    expect(applyFilters(files, { ...base, q: "DOC" }).map((f) => f.id)).toEqual([2]);
    expect(applyFilters(files, { ...base, kinds: new Set(["jpg"]) })).toHaveLength(2);
    expect(applyFilters(files, { ...base, onlyDeleted: true }).map((f) => f.id)).toEqual([1, 2]);
    expect(applyFilters(files, { ...base, minQuality: 50 })).toHaveLength(2);
    expect(applyFilters(files, { ...base, folder: "/Fotos/Viaje" }).map((f) => f.id)).toEqual([3]);
    expect(applyFilters(files, { ...base, folder: "/Fotos" }).map((f) => f.id)).toEqual([1, 3]); // "/Fotos" must not match "/FotosX"
  });
  it("chunks id lists to stay below the request size limit", () => {
    const c = chunkIds(Array.from({ length: 9001 }, (_, i) => i));
    expect(c.map((x) => x.length)).toEqual([4000, 4000, 1001]);
    expect(JSON.stringify({ ids: c[0] }).length).toBeLessThan(60_000);
  });
  it("detects text vs binary previews", () => {
    expect(looksLikeText(new TextEncoder().encode("hola\ncafé"))).toBe(true);
    expect(looksLikeText(new Uint8Array([0, 1, 2, 3, 255, 254, 0, 0]))).toBe(false);
    expect(b64ToBytes("Zm9v")).toEqual(new Uint8Array([102, 111, 111]));
  });
  it("appends streamed cells without gaps or duplicates", () => {
    let m = appendCells("", 0, "00d");
    m = appendCells(m, 0, "00d");        // replay
    m = appendCells(m, 2, "ds0");        // overlap
    m = appendCells(m, 9, "1");          // gap → ignored
    expect(m).toBe("00ds0");
  });
});

describe("mock helper semantics", () => {
  it("a real zero wipe makes the disk verify as 100 % zero; a dry-run does not", async () => {
    const b = createMock({ delaySecs: 0, tickMs: 2, speedMiBs: 1e9 });
    const evs: HelperEvent[] = []; b.onEvent((e) => evs.push(e));
    const done = (job: number) => new Promise<any>((res) => { const t = setInterval(() => { const e = evs.find((x) => x.event === "job_done" && x.job === job); if (e) { clearInterval(t); res(e); } }, 5); });
    const wipe = async () => { const p: any = await b.call({ op: "prepare", action: { kind: "wipe", device_id: "DISK-1", method: "zero", verify: "last" } }); const x: any = await b.call({ op: "execute", confirm_id: p.result.confirm_id, acknowledged: true, typed: "DISK-1" }); await done(x.result.job_id); };
    const inspect = async () => { const r: any = await b.call({ op: "inspect", source: { kind: "device", device_id: "DISK-1" }, cells: 64 }); return (await done(r.result.job_id)).result.report; };
    await wipe();                                  // dry-run
    expect((await inspect()).all_zero).toBe(false);
    await b.setMode(true);
    await wipe();                                  // real
    const rep = await inspect();
    expect(rep.all_zero).toBe(true);
    expect(rep.cells).toBe("0".repeat(64));
    expect(dirtyMap(64)).toHaveLength(64);
  });
});

describe("real-mode switch", () => {
  it("requires the checkbox and the typed phrase, then flips the banner", async () => {
    cleanup();
    render(<App backend={createMock({ tickMs: 5 })} />);
    expect(await screen.findByText("SIMULACIÓN")).toBeTruthy();
    fireEvent.click(await screen.findByRole("button", { name: /activar modo real/i }));
    const dlg = await screen.findByRole("dialog");
    const go = within(dlg).getByRole("button", { name: /activar modo real/i }) as HTMLButtonElement;
    expect(go.disabled).toBe(true);
    fireEvent.click(within(dlg).getByRole("checkbox"));
    expect(go.disabled).toBe(true);
    fireEvent.change(within(dlg).getByRole("textbox"), { target: { value: "modo real" } });
    expect(go.disabled).toBe(false);
    fireEvent.click(go);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull(), { timeout: 3000 });
    expect(await screen.findByText("MODO REAL")).toBeTruthy();
  });
});

describe("unlock", () => {
  it("lets an in-use disk be unlocked (elevated helper releases it) but never the system disk", async () => {
    cleanup();
    render(<App backend={createMock({ delaySecs: 1, tickMs: 5 })} initialTab="wipe" />);
    const usb = await screen.findByRole("button", { name: /DISK-2/ });
    expect((usb as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(await screen.findByRole("button", { name: /Desbloquear$/ }));
    const dlg = await screen.findByRole("dialog");
    fireEvent.click(within(dlg).getByRole("button", { name: /privilegios elevados/i }));
    await waitFor(() => expect((screen.getByRole("button", { name: /DISK-2/ }) as HTMLButtonElement).disabled).toBe(false));
    expect((screen.getByRole("button", { name: /DISK-0/ }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.queryAllByRole("button", { name: /Desbloquear$/ })).toHaveLength(0); // only DISK-0 is left locked and it has no unlock
    expect(screen.getByText(/bloqueado para escritura de forma permanente/)).toBeTruthy();
  });
});

describe("verify screen", () => {
  it("shows DATA REMAINS for a disk that still holds data, with a map, stats and hex samples", async () => {
    cleanup();
    render(<App backend={createMock({ tickMs: 3 })} initialTab="verify" />);
    await screen.findByRole("option", { name: /DISK-1/ });
    fireEvent.click(await screen.findByRole("button", { name: /inspeccionar disco/i }));
    const v = await screen.findByTestId("verdict", {}, { timeout: 5000 });
    expect(v.textContent).toContain("QUEDAN DATOS");
    expect(screen.getByRole("img", { name: /Mapa de la superficie/ })).toBeTruthy();
    expect(screen.getAllByRole("tab").length).toBeGreaterThanOrEqual(3);
    expect(screen.getByText(/Sector 0/)).toBeTruthy();
  });
  it("proves a zero-wiped disk: DISK CLEAN, 100 % zeros", async () => {
    cleanup();
    const b = createMock({ delaySecs: 0, tickMs: 2, speedMiBs: 1e9 });
    await b.setMode(true);
    const p: any = await b.call({ op: "prepare", action: { kind: "wipe", device_id: "DISK-1", method: "zero", verify: "last" } });
    const x: any = await b.call({ op: "execute", confirm_id: p.result.confirm_id, acknowledged: true, typed: "DISK-1" });
    await new Promise<void>((res) => { const off = b.onEvent((e) => { if (e.event === "job_done" && e.job === x.result.job_id) { off(); res(); } }); });
    render(<App backend={b} initialTab="verify" />);
    await screen.findByRole("option", { name: /DISK-1/ });
    fireEvent.change(screen.getByLabelText(/Dispositivo/), { target: { value: "DISK-1" } });
    fireEvent.click(screen.getByRole("button", { name: /inspeccionar disco/i }));
    const v = await screen.findByTestId("verdict", {}, { timeout: 5000 });
    expect(v.textContent).toContain("DISCO LIMPIO");
    expect(screen.getByText(/Prueba: 100 % ceros/)).toBeTruthy();
  });
});

describe("recovery explorer", () => {
  it("scans, browses folders, previews, and recovers one file with progress and an untouched-source proof", async () => {
    cleanup();
    render(<App backend={createMock({ tickMs: 4 })} initialTab="recover" />);
    await screen.findByRole("option", { name: /DISK-1/ });
    fireEvent.click(await screen.findByRole("button", { name: /^escanear$/i }));
    await screen.findByRole("tree", {}, { timeout: 5000 });
    expect(screen.getByText(/de 0|\d+ \/ \d+ archivos encontrados/)).toBeTruthy();
    // folder navigation narrows the list
    fireEvent.click(screen.getByRole("button", { name: /Fotos/ }));
    await waitFor(() => expect(screen.getByText(/^7 \/ 18/)).toBeTruthy());
    // preview of an image
    fireEvent.click(screen.getByText("boda.png"));
    expect(await screen.findByRole("img", { name: "boda.png" }, { timeout: 3000 })).toBeTruthy();
    // recover this single file
    fireEvent.click(screen.getByRole("button", { name: /recuperar este archivo/i }));
    expect(await screen.findByText(/1 recuperados/, {}, { timeout: 5000 })).toBeTruthy();
    expect(screen.getByText(/Origen intacto/)).toBeTruthy();
  });
  it("recover-all covers the whole scan; selected covers only the ticked files", async () => {
    cleanup();
    render(<App backend={createMock({ tickMs: 2 })} initialTab="recover" />);
    await screen.findByRole("option", { name: /DISK-1/ });
    fireEvent.click(await screen.findByRole("button", { name: /^escanear$/i }));
    await screen.findByRole("tree", {}, { timeout: 5000 });
    fireEvent.click(screen.getByRole("checkbox", { name: "boda.png" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "notas.txt" }));
    fireEvent.click(screen.getByRole("button", { name: /recuperar seleccionados \(2/i }));
    expect(await screen.findByText(/2 recuperados/, {}, { timeout: 5000 })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /cerrar/i }));
    fireEvent.click(screen.getByRole("button", { name: /recuperar todo \(18\)/i }));
    expect(await screen.findByText(/18 recuperados/, {}, { timeout: 8000 })).toBeTruthy();
  });
});
