Object.defineProperty(navigator, "language", { value: "es-ES", configurable: true });
import { describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import App from "./App";
import { createMock } from "./lib/mock";
import { phraseMatches, fmtBytes, fmtEta, reasonText } from "./lib/format";
import { DiskHeatMap } from "./components/DiskHeatMap";
import { I18nProvider, dictionaries } from "./lib/i18n";

describe("format helpers", () => {
  it("accepts the disk id or the serial tail, case-insensitively, nothing else", () => {
    expect(phraseMatches("disk-1", "DISK-1", "TST1234WXYZ")).toBe(true);
    expect(phraseMatches(" wxyz ", "DISK-1", "TST1234WXYZ")).toBe(true);
    expect(phraseMatches("XYZ", "DISK-1", "TST1234WXYZ")).toBe(false);
    expect(phraseMatches("", "DISK-1", null)).toBe(false);
    expect(fmtBytes(20 * 2 ** 30)).toBe("20.0 GiB");
    expect(fmtEta(3700)).toBe("1h 1m");
  });
  it("renders protection reasons from strings and one-key objects", () => {
    expect(reasonText("OsSystemFlag")).toBe("OsSystemFlag");
    expect(reasonText({ InUse: "E:\\" })).toBe("InUse(E:\\)");
    expect(reasonText({ EfiPartition: 1 })).toBe("EfiPartition(1)");
    expect(reasonText({ Swap: null })).toBe("Swap");
    expect(reasonText({ kind: "system_mount", detail: "/" })).toBe("system_mount(/)");
    expect(reasonText({ kind: "os_system_flag" })).toBe("os_system_flag");
  });
  it("has the same keys in both languages", () => {
    expect(Object.keys(dictionaries.en).sort()).toEqual(Object.keys(dictionaries.es).sort());
  });
});

describe("heat map", () => {
  it("exposes accessible progress and highlights bad blocks", () => {
    const { container } = render(<I18nProvider initial="en"><DiskHeatMap percent={50} bad={[3]} cells={100} /></I18nProvider>);
    expect(screen.getByRole("img").getAttribute("aria-label")).toContain("50%");
    expect(container.querySelectorAll(".bg-danger-500").length).toBe(2); // the bad cell + legend swatch
  });
});

describe("wipe wizard (mock helper)", () => {
  it("never lets a protected disk be selected, and gates the start button behind checkbox + phrase", async () => {
    cleanup();
    render(<App backend={createMock({ delaySecs: 1 })} initialTab="wipe" />);
    const sys = await screen.findByRole("button", { name: /DISK-0/ });
    expect((sys as HTMLButtonElement).disabled).toBe(true);
    const test = await screen.findByRole("button", { name: /DISK-1/ });
    fireEvent.click(test);
    fireEvent.click(screen.getByRole("button", { name: /siguiente/i }));
    await screen.findByText(/Método de borrado/);
    fireEvent.click(await screen.findByRole("button", { name: /siguiente/i }));
    await screen.findByText(/Revisa lo que va a ocurrir/);
    fireEvent.click(await screen.findByRole("button", { name: /siguiente/i }));
    const start = await screen.findByRole("button", { name: /iniciar/i });
    expect((start as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(screen.getByRole("checkbox"));
    expect((start as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "WRONG" } });
    expect((start as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "wxyz" } });
    expect((start as HTMLButtonElement).disabled).toBe(false);
  });

  it("the countdown can be cancelled and nothing is executed", async () => {
    cleanup();
    const be = createMock({ delaySecs: 2 });
    const spy = vi.spyOn(be, "call");
    render(<App backend={be} initialTab="wipe" />);
    fireEvent.click(await screen.findByRole("button", { name: /DISK-1/ }));
    fireEvent.click(screen.getByRole("button", { name: /siguiente/i }));
    await screen.findByText(/Método de borrado/);
    fireEvent.click(await screen.findByRole("button", { name: /siguiente/i }));
    await screen.findByText(/Revisa/);
    fireEvent.click(await screen.findByRole("button", { name: /siguiente/i }));
    fireEvent.click(await screen.findByRole("checkbox"));
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "DISK-1" } });
    fireEvent.click(screen.getByRole("button", { name: /iniciar/i }));
    fireEvent.click(await screen.findByRole("button", { name: /cancelar cuenta atrás/i }));
    await act(async () => { await new Promise((r) => setTimeout(r, 2300)); });
    expect(spy.mock.calls.some((c) => (c[0] as any).op === "execute")).toBe(false);
  });

  it("full run: execute after the countdown, progress arrives and completes", async () => {
    cleanup();
    render(<App backend={createMock({ delaySecs: 1, speedMiBs: 20000 })} initialTab="wipe" />);
    fireEvent.click(await screen.findByRole("button", { name: /DISK-1/ }));
    fireEvent.click(screen.getByRole("button", { name: /siguiente/i }));
    await screen.findByText(/Método de borrado/);
    fireEvent.click(await screen.findByRole("button", { name: /siguiente/i }));
    await screen.findByText(/Revisa/);
    fireEvent.click(await screen.findByRole("button", { name: /siguiente/i }));
    fireEvent.click(await screen.findByRole("checkbox"));
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "DISK-1" } });
    fireEvent.click(screen.getByRole("button", { name: /iniciar/i }));
    await waitFor(() => expect(screen.getByText("Completado")).toBeTruthy(), { timeout: 8000 });
  }, 12000);
});
