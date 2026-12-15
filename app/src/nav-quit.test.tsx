Object.defineProperty(navigator, "language", { value: "es-ES", configurable: true });
import { describe, expect, it, beforeAll, vi } from "vitest";
vi.setConfig({ testTimeout: 30000 });
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import App from "./App";
import { createMock } from "./lib/mock";
import { labelProblem, validLabel } from "./screens/Screens";
import type { Backend, HelperEvent } from "./lib/types";

beforeAll(() => {
  (globalThis as any).ResizeObserver = class { observe() {} disconnect() {} unobserve() {} };
  HTMLCanvasElement.prototype.getContext = (() => new Proxy({}, { get: () => () => ({ addColorStop() {} }), set: () => true })) as any;
});

const nav = () => within(screen.getByRole("navigation", { name: "main" }));
const navBtn = (re: RegExp) => nav().getByRole("button", { name: re }) as HTMLButtonElement;
const SECTIONS = [/Dispositivos/, /Borrado seguro/, /^▦?\s*Formato/, /Preparar disco/, /Verificar disco/, /Recuperación/, /Actividad/];

/** Wizard (wipe / format / prepare): device → … → typed confirmation → start. `nexts` = how many "Siguiente" clicks lead to the confirm step. */
async function startWizard(device: string, nexts: number, typed = device) {
  fireEvent.click(await screen.findByRole("button", { name: new RegExp(device) }));
  for (let i = 0; i < nexts; i++) {
    fireEvent.click(await screen.findByRole("button", { name: /siguiente/i }));
    await new Promise((r) => setTimeout(r, 450)); // the step transition animates out before the next one is there
  }
  fireEvent.click(await screen.findByRole("checkbox"));
  fireEvent.change(screen.getByRole("textbox"), { target: { value: typed } });
  fireEvent.click(screen.getByRole("button", { name: /iniciar/i }));
}

describe("QUIT button", () => {
  it("is in the sidebar; confirming closes the app through the backend (helper included), cancelling does not", async () => {
    cleanup();
    const b = createMock({ tickMs: 5 });
    render(<App backend={b} />);
    await screen.findByText(/DISK-2/);
    const quit = nav().getByRole("button", { name: /QUIT/ });
    expect(quit).toBeTruthy();

    fireEvent.click(quit);
    const dlg = await screen.findByRole("dialog");
    expect(within(dlg).getByText(/helper privilegiado/)).toBeTruthy();
    expect(within(dlg).queryByRole("alert")).toBeNull(); // nothing is running: no warning
    fireEvent.click(within(dlg).getByRole("button", { name: /cancelar/i }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(b.quitCalls).toBe(0);

    fireEvent.click(quit);
    fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: /^salir$/i }));
    await waitFor(() => expect(b.quitCalls).toBe(1));
    expect(await screen.findByText(/VoidForge se ha cerrado/)).toBeTruthy();
    expect(screen.queryByRole("navigation")).toBeNull();
  });

  it("warns that a running process will be cancelled", async () => {
    cleanup();
    const b = createMock({ delaySecs: 1, speedMiBs: 5, tickMs: 40 });
    render(<App backend={b} initialTab="wipe" />);
    await startWizard("DISK-1", 3);
    await screen.findByRole("button", { name: /detener|stop/i }, { timeout: 8000 });
    fireEvent.click(nav().getByRole("button", { name: /QUIT/ }));
    const dlg = await screen.findByRole("dialog");
    expect(within(dlg).getByRole("alert").textContent).toMatch(/proceso en curso.*wipe DISK-1.*cancelará/i);
    expect(within(dlg).getByRole("button", { name: /cancelar el proceso y salir/i })).toBeTruthy();
    fireEvent.click(within(dlg).getByRole("button", { name: /cancelar el proceso y salir/i }));
    await waitFor(() => expect(b.quitCalls).toBe(1));
  });
});

describe("navigation is locked while a process runs", () => {
  it("wipe: every other section is disabled (and clicking does nothing) until the process is stopped", async () => {
    cleanup();
    const b = createMock({ delaySecs: 1, speedMiBs: 5, tickMs: 40 });
    render(<App backend={b} initialTab="wipe" />);
    await screen.findByText(/DISK-2/);
    // idle: everything is reachable
    for (const s of SECTIONS) expect(navBtn(s).disabled).toBe(false);

    await startWizard("DISK-1", 3);
    await screen.findByRole("button", { name: /detener|stop/i }, { timeout: 8000 });
    await waitFor(() => expect(navBtn(/Dispositivos/).disabled).toBe(true));
    for (const s of SECTIONS) {
      const btn = navBtn(s);
      if (/Borrado seguro/.test(String(s))) { expect(btn.disabled).toBe(false); expect(btn.getAttribute("aria-current")).toBe("page"); }
      else expect(btn.disabled, String(s)).toBe(true);
    }
    expect(nav().getByText(/En curso:/).textContent).toMatch(/wipe DISK-1/);
    fireEvent.click(navBtn(/Dispositivos/)); // disabled: must not navigate
    expect(navBtn(/Borrado seguro/).getAttribute("aria-current")).toBe("page");
    // the real-mode switch restarts the helper: also locked
    expect((screen.getByRole("button", { name: /activar modo real/i }) as HTMLButtonElement).disabled).toBe(true);

    fireEvent.click(screen.getByRole("button", { name: /detener|stop/i }));
    await screen.findByText(/cancelad/i, {}, { timeout: 8000 });
    await waitFor(() => { for (const s of SECTIONS) expect(navBtn(s).disabled, String(s)).toBe(false); });
    expect(nav().queryByText(/En curso:/)).toBeNull();
    fireEvent.click(navBtn(/Dispositivos/));
    await waitFor(() => expect(navBtn(/Dispositivos/).getAttribute("aria-current")).toBe("page"));
  });

  it("verify: locked while the surface is being inspected, free again afterwards", async () => {
    cleanup();
    render(<App backend={createMock({ tickMs: 120 })} initialTab="verify" />);
    await screen.findByRole("option", { name: /DISK-1/ });
    fireEvent.change(screen.getByLabelText(/Dispositivo/), { target: { value: "DISK-1" } });
    fireEvent.click(screen.getByRole("button", { name: /inspeccionar disco/i }));
    await waitFor(() => expect(navBtn(/Dispositivos/).disabled).toBe(true));
    expect(navBtn(/Recuperación/).disabled).toBe(true);
    expect(navBtn(/Verificar disco/).disabled).toBe(false);
    await screen.findByTestId("verdict", {}, { timeout: 15000 });
    await waitFor(() => expect(navBtn(/Dispositivos/).disabled).toBe(false), { timeout: 5000 });
  });

  it("recovery: locked while scanning", async () => {
    cleanup();
    render(<App backend={createMock({ tickMs: 100 })} initialTab="recover" />);
    await screen.findByRole("option", { name: /DISK-1/ });
    fireEvent.click(await screen.findByRole("button", { name: /^escanear$/i }));
    await waitFor(() => expect(navBtn(/Borrado seguro/).disabled).toBe(true));
    expect(navBtn(/Recuperación/).disabled).toBe(false);
    await screen.findByRole("tree", {}, { timeout: 15000 });
    await waitFor(() => expect(navBtn(/Borrado seguro/).disabled).toBe(false), { timeout: 5000 });
  });

  it("a job that finished before its id was known does not lock the app forever", async () => {
    cleanup();
    const inner = createMock({ delaySecs: 0, speedMiBs: 5, tickMs: 40 });
    const listeners = new Set<(e: HelperEvent) => void>();
    // the helper's "job_done" reaches the GUI before the reply to `execute`
    const b: Backend = { ...inner, onEvent: (cb) => { listeners.add(cb); const off = inner.onEvent(cb); return () => { listeners.delete(cb); off(); }; },
      call: async (req) => { const r = await inner.call(req); if (req.op === "execute" && r.ok) listeners.forEach((l) => l({ event: "job_done", job: r.result.job_id, status: "completed", result: {} })); return r; } };
    render(<App backend={b} initialTab="wipe" />);
    await startWizard("DISK-1", 3);
    await screen.findByText("Completado", {}, { timeout: 8000 });
    for (const s of SECTIONS) expect(navBtn(s).disabled, String(s)).toBe(false);
    await inner.call({ op: "cancel", job_id: 1 });
  });

  it("if the helper goes away mid-job, the lock is released", async () => {
    cleanup();
    const inner = createMock({ delaySecs: 0, speedMiBs: 5, tickMs: 40 });
    let dead = false;
    const b: Backend = { ...inner, call: async (req) => { if (dead) throw new Error("helper connection lost"); return inner.call(req); } };
    render(<App backend={b} initialTab="wipe" pollMs={60} />);
    await startWizard("DISK-1", 3);
    await waitFor(() => expect(navBtn(/Dispositivos/).disabled).toBe(true), { timeout: 8000 });
    dead = true; // from now on every request fails: the helper process is gone
    await waitFor(() => expect(navBtn(/Dispositivos/).disabled).toBe(false), { timeout: 8000 });
    expect(await screen.findByText(/Helper desconectado/)).toBeTruthy();
    expect(nav().queryByText(/En curso:/)).toBeNull();
    fireEvent.click(navBtn(/Actividad/));
    expect(await screen.findByText("interrupted")).toBeTruthy(); // the job is listed as interrupted, not as running forever
    await inner.call({ op: "cancel", job_id: 1 });
  });
});

describe("Prepare disk (partition table + filesystem + optional mount)", () => {
  it("label rules match the helper's", () => {
    expect(validLabel("Datos")).toBe(true);
    expect(validLabel("Mi disco_2.0-x")).toBe(true);
    for (const bad of ["-x", " x", "x ", "año", "a:b", "a/b", "a;b", "$(x)"]) expect(validLabel(bad), bad).toBe(false);
    expect(labelProblem("", "ext4")).toBeNull();
    expect(labelProblem("ABCDEFGHIJKL", "exfat")).toBe("long"); // 12 > 11
    expect(labelProblem("ABCDEFGHIJKL", "ntfs")).toBeNull();
    expect(labelProblem("a:b", "ext4")).toBe("invalid");
  });

  it("a wiped disk is empty: Prepare says so, formats it, and mounts it only when asked", async () => {
    cleanup();
    const b = createMock({ delaySecs: 0, speedMiBs: 1e9, tickMs: 5 });
    await b.setMode(true); // real mode: the mock then really changes the disk
    render(<App backend={b} initialTab="wipe" />);
    // 1. secure wipe of DISK-1 → it has no partitions left
    await startWizard("DISK-1", 3);
    await screen.findByText("Completado", {}, { timeout: 8000 });
    // 2. Prepare: DISK-1 is blank
    fireEvent.click(navBtn(/Preparar disco/));
    fireEvent.click(await screen.findByRole("button", { name: /DISK-1/ }));
    fireEvent.click(screen.getByRole("button", { name: /siguiente/i }));
    expect(await screen.findByText(/no tiene particiones: está vacío/)).toBeTruthy();
    expect((screen.getByRole("checkbox", { name: /montar el disco al terminar/i }) as HTMLInputElement).checked).toBe(false); // opt-in
    fireEvent.change(screen.getByLabelText(/Tabla de particiones/), { target: { value: "mbr" } });
    fireEvent.change(screen.getByLabelText(/Sistema de archivos/), { target: { value: "exfat" } });
    fireEvent.change(screen.getByLabelText(/Nombre del volumen/), { target: { value: "MiUSB" } });
    fireEvent.click(screen.getByRole("checkbox", { name: /montar el disco al terminar/i }));
    fireEvent.click(screen.getByRole("button", { name: /siguiente/i }));
    expect(await screen.findByText(/mount the new volume/)).toBeTruthy(); // the review step says what will happen
    fireEvent.click(screen.getByRole("button", { name: /siguiente/i }));
    fireEvent.click(await screen.findByRole("checkbox"));
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "DISK-1" } });
    fireEvent.click(screen.getByRole("button", { name: /iniciar/i }));
    expect(await screen.findByText(/Montado en/, {}, { timeout: 8000 })).toBeTruthy();
    expect(screen.getByText("/run/media/user/MiUSB")).toBeTruthy();
    // 3. the Devices list now shows the volume as mounted
    fireEvent.click(navBtn(/Dispositivos/));
    expect(await screen.findByText(/Montado: \/run\/media\/user\/MiUSB/i)).toBeTruthy();
  });

  it("without the mount checkbox the disk is formatted but left unmounted, and the result says so", async () => {
    cleanup();
    const b = createMock({ delaySecs: 0, speedMiBs: 1e9, tickMs: 5 });
    await b.setMode(true);
    render(<App backend={b} initialTab="prepare" />);
    fireEvent.click(await screen.findByRole("button", { name: /DISK-1/ }));
    fireEvent.click(screen.getByRole("button", { name: /siguiente/i }));
    expect(await screen.findByText(/tiene particiones! Se borrará/)).toBeTruthy(); // DISK-1 still has data in the mock
    fireEvent.click(screen.getByRole("button", { name: /siguiente/i }));
    expect(await screen.findByText(/leave the new volume/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /siguiente/i }));
    fireEvent.click(await screen.findByRole("checkbox"));
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "DISK-1" } });
    fireEvent.click(screen.getByRole("button", { name: /iniciar/i }));
    expect(await screen.findByText(/No se ha montado, como pediste/, {}, { timeout: 8000 })).toBeTruthy();
    expect(screen.queryByText(/Montado en/)).toBeNull();
  });

  it("an invalid label blocks the wizard with an explanation; a too long one names the limit", async () => {
    cleanup();
    render(<App backend={createMock({ tickMs: 5 })} initialTab="prepare" />);
    fireEvent.click(await screen.findByRole("button", { name: /DISK-1/ }));
    fireEvent.click(screen.getByRole("button", { name: /siguiente/i }));
    const next = () => screen.getByRole("button", { name: /siguiente/i }) as HTMLButtonElement;
    fireEvent.change(await screen.findByLabelText(/Nombre del volumen/), { target: { value: "bad;name" } });
    expect(screen.getByRole("alert").textContent).toMatch(/Solo letras/);
    expect(next().disabled).toBe(true);
    fireEvent.change(screen.getByLabelText(/Sistema de archivos/), { target: { value: "fat32" } });
    fireEvent.change(screen.getByLabelText(/Nombre del volumen/), { target: { value: "ABCDEFGHIJKL" } });
    expect(screen.getByRole("alert").textContent).toMatch(/máximo 11/);
    expect(next().disabled).toBe(true);
    fireEvent.change(screen.getByLabelText(/Nombre del volumen/), { target: { value: "OK_1" } });
    expect(next().disabled).toBe(false);
  });

  it("the Prepare button on a disk's card opens the wizard with that disk already picked", async () => {
    cleanup();
    render(<App backend={createMock({ tickMs: 5 })} />);
    await screen.findByText(/DISK-2/);
    // [0] is the sidebar entry; the cards follow in device order (DISK-0 is a locked system disk: no button)
    fireEvent.click(screen.getAllByRole("button", { name: /Preparar disco/ })[1]);
    await waitFor(() => expect(navBtn(/Preparar disco/).getAttribute("aria-current")).toBe("page"));
    await waitFor(() => expect((screen.getByRole("button", { name: /siguiente/i }) as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(screen.getByRole("button", { name: /siguiente/i }));
    expect(await screen.findByText(/Test Disk 20G/)).toBeTruthy(); // DISK-1
  });

  it("on Windows only NTFS / exFAT / FAT32 are offered and mounting means a drive letter", async () => {
    cleanup();
    render(<App backend={createMock({ tickMs: 5, platform: "windows" })} initialTab="prepare" />);
    fireEvent.click(await screen.findByRole("button", { name: /DISK-1/ }));
    fireEvent.click(screen.getByRole("button", { name: /siguiente/i }));
    const fs = (await screen.findByLabelText(/Sistema de archivos/)) as HTMLSelectElement;
    expect([...fs.options].map((o) => o.value)).toEqual(["ntfs", "exfat", "fat32"]);
    expect(screen.getByText(/letra de unidad/)).toBeTruthy();
  });

  it("the template-based Format tab has the same mount option", async () => {
    cleanup();
    render(<App backend={createMock({ tickMs: 5 })} initialTab="format" />);
    fireEvent.click(await screen.findByRole("button", { name: /DISK-1/ }));
    fireEvent.click(screen.getByRole("button", { name: /siguiente/i }));
    expect(await screen.findByRole("checkbox", { name: /montar el disco al terminar/i })).toBeTruthy();
  });
});
