import { describe, expect, it } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import { buildCommand, passColor, scrambleFrame } from "../lib";
import { COMMANDS, METHODS, ROADMAP, TESTS } from "../data/content";
import { ConfirmDemo } from "../components/Sections1";

class IO { observe() {} disconnect() {} unobserve() {} }
(globalThis as any).IntersectionObserver = IO;
(globalThis as any).matchMedia ??= () => ({ matches: true, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} });

describe("helpers", () => {
  it("builds commands", () => { expect(buildCommand("wipe", { "--device": "DISK-1", "--yes": true })).toBe("voidforge wipe --device DISK-1 --yes"); });
  it("quotes values with spaces", () => { expect(buildCommand("x", { "--a": "b c" })).toContain('"b c"'); });
  it("scramble reveals progressively", () => { expect(scrambleFrame("ABCD", 1)).toBe("ABCD"); expect(scrambleFrame("ABCD", 0)).not.toBe("ABCD"); expect(scrambleFrame("A B", 0.5, () => 0)[1]).toBe(" "); });
  it("pass colour is a valid hsl", () => { expect(passColor(1, 3)).toMatch(/^hsl\(/); });
});
describe("data integrity", () => {
  it("methods match the engine (11) and gutmann has 35 patterns", () => { expect(METHODS).toHaveLength(11); const g = METHODS.find((m) => m.id === "gutmann")!; expect(g.patterns).toHaveLength(35); METHODS.forEach((m) => expect(m.patterns).toHaveLength(m.passes)); });
  it("command ids unique and examples start with voidforge", () => { expect(new Set(COMMANDS.map((c) => c.id)).size).toBe(COMMANDS.length); COMMANDS.forEach((c) => expect(c.example.startsWith("voidforge")).toBe(true)); });
  it("tests never exceed total", () => { TESTS.forEach((t) => expect(t.value).toBeLessThanOrEqual(t.total)); });
  it("roadmap has items in every status", () => { for (const s of ["done", "next", "research", "later"]) expect(ROADMAP.some((r) => r.status === s)).toBe(true); });
});
describe("confirmation demo", () => {
  it("start is disabled until checkbox and typed id are correct", () => {
    render(<ConfirmDemo />);
    const start = screen.getByText("Iniciar (simulado)") as HTMLButtonElement; expect(start.disabled).toBe(true);
    fireEvent.click(screen.getByLabelText(/Entiendo/)); expect(start.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText(/Escribe el id/), { target: { value: "disk-7" } }); expect(start.disabled).toBe(false);
  });
  it("wrong phrase keeps it disabled", () => {
    render(<ConfirmDemo />); fireEvent.click(screen.getByLabelText(/Entiendo/)); fireEvent.change(screen.getByLabelText(/Escribe el id/), { target: { value: "DISK-1" } });
    expect((screen.getByText("Iniciar (simulado)") as HTMLButtonElement).disabled).toBe(true);
  });
});
